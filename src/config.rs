//! Reads and edits the `r_aspectratio` line in Deadlock's gameinfo.gi.
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

const DEADLOCK_APP_ID: u32 = 1422450;

/// The game's config file, and where we remember the value (outside the game folder, so updates can't wipe it).
pub struct Files {
    pub config: PathBuf,
    pub saved: PathBuf,
    /// Remembers a gameinfo.gi the user pointed to, for when Steam can't find the game.
    pub location: PathBuf,
}

pub struct Loaded {
    pub value: Option<f64>,
    /// An update had wiped the value and it was put back.
    pub restored: bool,
    /// False when the value couldn't be stored for the next update.
    pub remembered: bool,
}

impl Files {
    /// Uses the given gameinfo.gi (dropped onto the window or the exe), otherwise asks Steam.
    pub fn find(config: Option<PathBuf>) -> Result<Self, String> {
        let appdata = std::env::var_os("APPDATA").ok_or("Windows didn't say where to keep settings (APPDATA).")?;
        let folder = Path::new(&appdata).join("deadlock-fov");
        let location = folder.join("location.txt");
        Ok(Self {
            config: match config {
                Some(path) if is_deadlocks(&path) => path,
                Some(_) => return Err("That isn't Deadlock's gameinfo.gi.".into()),
                None => steam_or_remembered(find_in_steam(), &location)?,
            },
            saved: folder.join("value.txt"),
            location,
        })
    }

    pub fn remember_location(&self) {
        // If this fails, the only cost is choosing the file again next time.
        _ = self.location.parent().map(fs::create_dir_all);
        _ = fs::write(&self.location, self.config.to_string_lossy().as_bytes());
    }

    pub fn load(&self) -> Result<Loaded, String> {
        let data = fs::read(&self.config).map_err(|e| format!("Couldn't read gameinfo.gi: {e}"))?;
        if let Some(value) = read_value(&data)? {
            return Ok(Loaded {
                value: Some(value),
                restored: false,
                remembered: self.remember(value), // also a value typed into the file by hand
            });
        }
        let value = fs::read(&self.saved).ok().and_then(|text| parse(&text));
        let remembered = value.map_or(Ok(true), |value| self.save(value))?;
        Ok(Loaded {
            value,
            restored: value.is_some(),
            remembered,
        })
    }

    /// Returns whether the value was also remembered for the next update.
    pub fn save(&self, value: f64) -> Result<bool, String> {
        let data = fs::read(&self.config).map_err(|e| format!("Couldn't read gameinfo.gi: {e}"))?;
        let data = with_value(&data, value)?;
        replace_file(&self.config, &data).map_err(|e| format!("Couldn't write gameinfo.gi: {e}"))?;
        Ok(self.remember(value))
    }

    fn remember(&self, value: f64) -> bool {
        _ = self.saved.parent().map(fs::create_dir_all); // if this fails, so does the write
        fs::write(&self.saved, format!("{value:.2}")).is_ok()
    }
}

/// Other Source games have a gameinfo.gi too, but not in a folder called citadel.
fn is_deadlocks(path: &Path) -> bool {
    let is = |name: Option<&OsStr>, wanted| name.is_some_and(|name| name.eq_ignore_ascii_case(wanted));
    is(path.file_name(), "gameinfo.gi") && is(path.parent().and_then(Path::file_name), "citadel")
}

fn steam_or_remembered(steam: Result<PathBuf, String>, location: &Path) -> Result<PathBuf, String> {
    if steam.as_ref().is_ok_and(|path| path.is_file()) {
        return steam;
    }
    match fs::read_to_string(location) {
        Ok(path) if Path::new(&path).is_file() => Ok(path.into()),
        _ => steam,
    }
}

fn find_in_steam() -> Result<PathBuf, String> {
    let steam = steamlocate::locate().map_err(|e| format!("Couldn't find Steam: {e}"))?;
    let (app, library) = steam
        .find_app(DEADLOCK_APP_ID)
        .map_err(|e| format!("Couldn't read your Steam library: {e}"))?
        .ok_or("Steam doesn't list Deadlock as installed.")?;
    Ok(library.resolve_app_dir(&app).join(r"game\citadel\gameinfo.gi"))
}

/// Writes next to the file and swaps it in, so a crash never leaves a half-written game config.
fn replace_file(path: &Path, data: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("gi.fovtmp");
    let write = || {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(data)?;
        file.sync_all() // on the disk before the swap, so a power cut can't leave an empty config
    };
    write()
        .and_then(|()| fs::rename(&tmp, path))
        .inspect_err(|_| _ = fs::remove_file(&tmp))
}

fn parse(text: &[u8]) -> Option<f64> {
    let value: f64 = std::str::from_utf8(text).ok()?.trim().parse().ok()?;
    (value.is_finite() && value > 0.0).then_some(value)
}

fn read_value(data: &[u8]) -> Result<Option<f64>, String> {
    Ok(scan(data)?.values.first().and_then(|range| parse(&data[range.clone()])))
}

fn with_value(data: &[u8], value: f64) -> Result<Vec<u8>, String> {
    let scan = scan(data)?;
    let mut out = data.to_vec();
    if !scan.values.is_empty() {
        for range in scan.values.into_iter().rev() {
            out.splice(range, format!("{value:.2}").into_bytes());
        }
        return Ok(out);
    }
    let [at] = scan.convars[..] else {
        return Err("Couldn't find the ConVars section in gameinfo.gi, so nothing was changed.".into());
    };
    let newline = if data[..at].ends_with(b"\r\n") { "\r\n" } else { "\n" };
    out.splice(
        at..at,
        format!("\t\t\"r_aspectratio\" \"{value:.2}\"{newline}").into_bytes(),
    );
    Ok(out)
}

#[derive(Default)]
struct Scan {
    /// Where each `r_aspectratio` value sits, without its quotes.
    values: Vec<Range<usize>>,
    /// The start of the first line inside each ConVars block.
    convars: Vec<usize>,
}

fn scan(data: &[u8]) -> Result<Scan, String> {
    let mut scan = Scan::default();
    let mut start = 0;
    let mut expect_brace = false;
    for line in data.split_inclusive(|&b| b == b'\n') {
        let end = start + line.len();
        let words = words(line);
        if let Some(key) = words.first().map(|r| &line[r.clone()]) {
            if key.eq_ignore_ascii_case(b"r_aspectratio") {
                let unclosed = |r: &Range<usize>| line[r.start - 1] == b'"' && line.get(r.end) != Some(&b'"');
                match words.get(1) {
                    Some(r) if &line[r.clone()] != b"{" && !unclosed(r) => {
                        scan.values.push(start + r.start..start + r.end)
                    }
                    _ => {
                        return Err(
                            "gameinfo.gi has an r_aspectratio entry this app can't edit. Delete it and try again."
                                .into(),
                        );
                    }
                }
            }
            let brace_ends_line = words.last().is_some_and(|r| &line[r.clone()] == b"{");
            if (key.eq_ignore_ascii_case(b"ConVars") || expect_brace) && brace_ends_line {
                scan.convars.push(end);
            }
            expect_brace = key.eq_ignore_ascii_case(b"ConVars") && words.len() == 1;
        }
        start = end;
    }
    Ok(scan)
}

/// Splits a line into words, dropping quotes and anything after `//`.
fn words(line: &[u8]) -> Vec<Range<usize>> {
    let mut words = Vec::new();
    let mut i = 0;
    while i < line.len() && !line[i..].starts_with(b"//") {
        if line[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let quoted = line[i] == b'"';
        let from = i + usize::from(quoted);
        let ends = |b: &u8| {
            if quoted {
                *b == b'"'
            } else {
                b.is_ascii_whitespace() || *b == b'"'
            }
        };
        let to = line[from..].iter().position(ends).map_or(line.len(), |n| from + n);
        words.push(from..to);
        i = to + usize::from(quoted);
    }
    words
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const STOCK: &str = "\"GameInfo\"\r\n{\r\n\tgame \"x\"\r\n\r\nConVars\r\n\t{\t \r\n\t\t\"rate\"\r\n\t\t{\r\n\t\t\t\"min\" \"1\"\r\n\t\t}\r\n\t\t\"fps_max\" \"400\"\r\n\t}\r\n}\r\n";

    fn stock_with(line: &str) -> String {
        STOCK.replacen("{\t \r\n", &format!("{{\t \r\n{line}\r\n"), 1)
    }

    fn edit(text: &str, value: f64) -> String {
        String::from_utf8(with_value(text.as_bytes(), value).unwrap()).unwrap()
    }

    #[test]
    fn adds_one_line_with_the_files_own_line_endings() {
        assert_eq!(edit(STOCK, 2.15), stock_with("\t\t\"r_aspectratio\" \"2.15\""));
        let unix = STOCK.replace("\r\n", "\n");
        assert_eq!(
            edit(&unix, 2.15),
            stock_with("\t\t\"r_aspectratio\" \"2.15\"").replace("\r\n", "\n")
        );
        assert_eq!(
            edit("\"ConVars\" {\n}\n", 2.0),
            "\"ConVars\" {\n\t\t\"r_aspectratio\" \"2.00\"\n}\n"
        );
    }

    #[test]
    fn replaces_only_the_value() {
        for (before, after) in [
            ("\t\t\"r_aspectratio\" \"2.1\"", "\t\t\"r_aspectratio\" \"2.50\""),
            (
                "\"r_aspectratio\"\t\"2.1\" // mine",
                "\"r_aspectratio\"\t\"2.50\" // mine",
            ),
            ("\"r_aspectratio\" \"\"", "\"r_aspectratio\" \"2.50\""),
            ("\"r_aspectratio\" \"-1\"", "\"r_aspectratio\" \"2.50\""),
            ("r_aspectratio 2.1", "r_aspectratio 2.50"),
        ] {
            assert_eq!(edit(&stock_with(before), 2.5), stock_with(after));
        }
    }

    #[test]
    fn ignores_a_commented_out_line() {
        let text = stock_with("\t\t// \"r_aspectratio\" \"2.1\"");
        assert_eq!(read_value(text.as_bytes()), Ok(None));
        assert_eq!(edit(&text, 2.5).matches("\"2.50\"").count(), 1);
    }

    #[test]
    fn refuses_files_it_does_not_understand() {
        let block = stock_with("\"r_aspectratio\"\r\n{\r\n\"default\" \"2\"\r\n}");
        for text in [
            "",
            "no such block\r\n",
            "ConVars\n{\n}\nConVars\n{\n}\n",
            &block,
            &stock_with("r_aspectratio {"),
            &stock_with("\"r_aspectratio\" \"2.1"),
        ] {
            assert!(with_value(text.as_bytes(), 2.0).is_err(), "{text}");
        }
    }

    pub(crate) fn files(name: &str) -> Files {
        let dir = std::env::temp_dir().join(format!("deadlock-fov-test-{}-{name}", std::process::id()));
        _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let files = Files {
            config: dir.join("gameinfo.gi"),
            saved: dir.join("app").join("value.txt"),
            location: dir.join("app").join("location.txt"),
        };
        fs::write(&files.config, STOCK).unwrap();
        files
    }

    #[test]
    fn puts_the_value_back_after_an_update() {
        let files = files("restore");
        assert_eq!(files.load().unwrap().value, None);
        assert_eq!(fs::read_to_string(&files.config).unwrap(), STOCK); // opening alone changes nothing

        files.save(2.5).unwrap();
        let loaded = files.load().unwrap();
        assert_eq!((loaded.value, loaded.restored), (Some(2.5), false));

        fs::write(&files.config, stock_with("\"r_aspectratio\" \"3.50\"")).unwrap(); // typed in by hand
        assert_eq!(files.load().unwrap().value, Some(3.5));
        fs::write(&files.config, STOCK).unwrap(); // wiped by an update
        let loaded = files.load().unwrap();
        assert_eq!((loaded.value, loaded.restored), (Some(3.5), true));
        assert_eq!(read_value(&fs::read(&files.config).unwrap()), Ok(Some(3.5)));
        fs::remove_dir_all(files.config.parent().unwrap()).unwrap();
    }

    #[test]
    #[allow(clippy::permissions_set_readonly_false)]
    fn a_failed_restore_keeps_the_saved_value() {
        let files = files("locked");
        files.save(2.5).unwrap();
        fs::write(&files.config, STOCK).unwrap();
        let mut permissions = fs::metadata(&files.config).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&files.config, permissions.clone()).unwrap();

        assert!(files.load().is_err());
        assert_eq!(fs::read_to_string(&files.saved).unwrap(), "2.50");
        assert_eq!(fs::read_dir(files.config.parent().unwrap()).unwrap().count(), 2); // no temp file left behind

        permissions.set_readonly(false);
        fs::set_permissions(&files.config, permissions).unwrap();
        assert!(files.load().unwrap().restored);
        fs::remove_dir_all(files.config.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_blocked_settings_folder_does_not_block_the_game_config() {
        let files = files("blocked");
        fs::write(files.saved.parent().unwrap(), "a file where the folder should be").unwrap();
        assert_eq!(files.save(2.5), Ok(false));
        let loaded = files.load().unwrap();
        assert_eq!((loaded.value, loaded.remembered), (Some(2.5), false));
        fs::remove_dir_all(files.config.parent().unwrap()).unwrap();
    }

    #[test]
    fn uses_the_chosen_location_only_when_steam_cannot_find_the_game() {
        let files = files("location");
        let not_found = || Err("no Steam".to_string());
        assert_eq!(steam_or_remembered(not_found(), &files.location), not_found());

        files.remember_location();
        let gone = files.config.with_file_name("gone.gi");
        assert_eq!(
            steam_or_remembered(not_found(), &files.location).as_ref(),
            Ok(&files.config)
        );
        assert_eq!(
            steam_or_remembered(Ok(gone.clone()), &files.location).as_ref(),
            Ok(&files.config)
        );

        let elsewhere = files.config.with_file_name("steam.gi");
        fs::write(&elsewhere, STOCK).unwrap();
        assert_eq!(
            steam_or_remembered(Ok(elsewhere.clone()), &files.location),
            Ok(elsewhere)
        );

        fs::remove_file(&files.config).unwrap(); // the game was moved again
        assert_eq!(steam_or_remembered(Ok(gone.clone()), &files.location), Ok(gone));
        fs::remove_dir_all(files.config.parent().unwrap()).unwrap();
    }

    #[test]
    fn only_accepts_deadlocks_own_file() {
        assert!(is_deadlocks(Path::new(r"D:\Games\Deadlock\game\Citadel\GameInfo.gi")));
        for path in [
            r"D:\csgo\gameinfo.gi",
            r"D:\citadel\gameinfo.gi.bak",
            r"D:\citadel",
            "gameinfo.gi",
            "",
        ] {
            assert!(!is_deadlocks(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn a_damaged_saved_value_counts_as_none() {
        let files = files("damaged");
        fs::create_dir_all(files.saved.parent().unwrap()).unwrap();
        for text in ["", "abc", "NaN", "inf", "-2", "0"] {
            fs::write(&files.saved, text).unwrap();
            assert_eq!(files.load().unwrap().value, None, "{text}");
        }
        fs::remove_dir_all(files.config.parent().unwrap()).unwrap();
    }
}
