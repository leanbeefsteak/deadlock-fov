# Deadlock FOV

A slider that makes your view in Deadlock wider than the in-game setting allows, and puts it back after game updates.

![The app: the FOV in degrees, a picture of how wide that view is, and a slider](screenshot.png)

## Install

1. Download `deadlock-fov.exe` from the [latest release](../../releases/latest).
2. Put it anywhere you like and double-click it. There is nothing else to install.

It runs on 64-bit Windows. The exe isn't signed, so Windows may say it "protected your PC". If you trust it, choose **More info**, then **Run anyway**. You can also build it yourself (see below). `THIRD-PARTY-LICENSES.txt` on the same page lists the free software inside the app; you don't need it to run anything.

## Use

- Move the slider, or click either number and type your own. It saves by itself.
- Restart Deadlock to see the change.
- **After a game update, open the app once.** Updates can wipe the setting, and opening the app puts it back.

The app finds Deadlock through Steam. If it can't, drag the game's `gameinfo.gi` file onto the app's window. The file is in `Deadlock\game\citadel`. The app doesn't remember where it was, so drag it again after each game update.

## What it changes

It sets one line, `"r_aspectratio"`, in the `ConVars` section of `gameinfo.gi`, and touches nothing else in that file. It remembers your value in `%APPDATA%\deadlock-fov\value.txt`.

The FOV in degrees is an estimate. The other number is the exact value in the file. High values can look stretched or fisheyed.

**To undo it**, delete the `r_aspectratio` line and the `%APPDATA%\deadlock-fov` folder.

## Build it yourself

Install [Rust](https://rustup.rs), then run this in the project folder:

```
cargo build --release
```

The app is then at `target\release\deadlock-fov.exe`.

## Note

This is an unofficial fan tool, not made or endorsed by Valve. It edits a game file, so use it at your own risk.
