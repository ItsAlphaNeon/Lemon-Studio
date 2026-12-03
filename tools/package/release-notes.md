{INTRO}

### Downloads

| | Install it | Or just the program | Its plugins for other DAWs (VST3 and CLAP) |
|---|---|---|---|
| Windows | `{WINDOWS_INSTALLER}` | `{WINDOWS_PROGRAM}` | `{WINDOWS_PLUGINS}` |
| Linux | `{LINUX_PROGRAM}` | | `{LINUX_PLUGINS}` |
| macOS (Apple silicon) | `{MACOS_INSTALLER}` | `{MACOS_PROGRAM}` | `{MACOS_PLUGINS}` |

Lemon Studio has its own plugins built in; the plugin downloads are for using them in other DAWs. The Windows
installer offers to install them too. Once installed, Lemon Studio checks for updates when it starts (Settings ▸
General ▸ Updates) and installs them itself, under the same file name, so shortcuts and pins keep working.

- **Windows:** run `{WINDOWS_INSTALLER}`. It installs for you only and needs no administrator rights. It isn't signed, so
  SmartScreen may say it doesn't recognise it: choose **More info** ▸ **Run anyway**.
- **Linux:** make the AppImage executable (`chmod +x {LINUX_PROGRAM}`, or in its file properties) and run it.
- **macOS:** open the `.dmg` and drag **{APP}** to Applications. Lemon Studio is not notarized by Apple (that needs a
  paid Apple Developer account the project doesn't have), so macOS stops it the first time: open it once, go to
  **System Settings ▸ Privacy & Security** and choose **Open Anyway**. Or, in Terminal:
  `xattr -dr com.apple.quarantine "/Applications/{APP}.app"`. The `.dmg` has these steps in it too. Updates Lemon
  Studio installs itself don't ask again.
- **Plugins:** unzip and copy the `VST3` folder's contents to your VST3 folder and the `CLAP` folder's to your CLAP
  folder (the zip's `README.txt` lists where those are). On macOS, also run
  `xattr -dr com.apple.quarantine` on the copied plugins, or DAWs won't load them.

{CHANGES}
