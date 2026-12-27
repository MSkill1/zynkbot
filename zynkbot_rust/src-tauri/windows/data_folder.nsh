; Zynkbot's Windows installer: one addition to the uninstaller (2026-12-26).
;
; Zynkbot keeps its database, its models and its settings in the folder "zynkbot" under
; AppData\Local (db.rs, get_app_data_dir), and the device's own id and name in the folder
; "Zynkbot" under AppData\Roaming (user_identity.rs). The uninstaller has a box, "Delete
; the application data", and the lines behind that box remove the two folders named after
; the app's id (ai.containai.zynkbot), which hold only the window's own leftovers. So a
; tester who checked the box still had every memory on the disk after the uninstall, and
; the next install found them again (reported with 0.9.7-beta3; Matt, 2026-12-26: "Go
; ahead and do the Windows uninstall fix.").
;
; This runs after the installer's own lines, on the same two conditions as they do: the
; box is checked, and this is not the uninstall that runs inside an update. The folders
; removed are those of the Windows account the uninstaller runs as. Where a person
; without administrator rights lets another account approve the uninstall, those are the
; other account's folders, as for the installer's own lines.
;
; What stays: the documents the person saved from Zynkbot, in "Zynkbot" under Documents.
; Those are the person's own files.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RmDir /r "$LOCALAPPDATA\zynkbot"
    RmDir /r "$APPDATA\Zynkbot"
  ${EndIf}
!macroend
