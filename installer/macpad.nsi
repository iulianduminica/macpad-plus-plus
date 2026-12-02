; MacPad++ — Windows installer (NSIS).
;
; Build:
;   makensis /DMACPAD_VERSION=0.1.3 /DMACPAD_EXE=..\target\release\macpad.exe ^
;          /DMACPAD_ROOT=.. /DMACPAD_OUT=..\dist installer\macpad.nsi
; tools\package.ps1 does that for you. Add /DMACPAD_PERUSER for a per-user
; install that needs no elevation.

!include "MUI2.nsh"
!include "x64.nsh"

; The installer's own icon, the Add/Remove Programs entry, and the shortcut that
; desktop users see. Without these every one of those shows the generic NSIS
; icon. The .ico carries 16/24/32/48/64/128/256 as PNG payloads, so it stays
; sharp at every DPI and in every list size.
!define MUI_ICON "${MACPAD_ROOT}\installer\images\macpad.ico"
!define MUI_UNICON "${MACPAD_ROOT}\installer\images\macpad.ico"

!ifndef MACPAD_VERSION
  !define MACPAD_VERSION "0.1.3"
!endif
!ifndef MACPAD_EXE
  !define MACPAD_EXE "..\target\release\macpad.exe"
!endif
!ifndef MACPAD_ROOT
  !define MACPAD_ROOT ".."
!endif
!ifndef MACPAD_OUT
  !define MACPAD_OUT "..\dist"
!endif

!define APP_NAME    "MacPad++"
!define EXE_NAME    "macpad.exe"
!define UNINST_KEY  "Software\Microsoft\Windows\CurrentVersion\Uninstall\MacPad"

; MACPAD_PERUSER installs into %LOCALAPPDATA% and writes HKCU, so it needs no
; elevation. That is a supported install mode, and it is what an automated
; test can exercise without a UAC prompt.
!ifdef MACPAD_PERUSER
  !define REG_ROOT  HKCU
  !define INST_DIR_DEFAULT "$LOCALAPPDATA\Programs\${APP_NAME}"
  RequestExecutionLevel user
!else
  !define REG_ROOT  HKLM
  !define INST_DIR_DEFAULT "$PROGRAMFILES64\${APP_NAME}"
  RequestExecutionLevel admin
!endif

Name "${APP_NAME} ${MACPAD_VERSION}"
OutFile "${MACPAD_OUT}\MacPad-${MACPAD_VERSION}-win64-Setup.exe"

; The file's version resource. makensis writes no VERSIONINFO unless the script
; asks for one, so its Properties sheet was blank on a published release while
; the program inside it carried a version. Every value comes from
; MACPAD_VERSION, the value the release is packaged with, so there is nothing
; typed here that can fall behind.
;
; VIProductVersion is the one field that cannot take the version string as it
; stands: it demands X.X.X.X, and the installer smoke test builds with a
; suffixed version ("0.1.7-smoke") so its output cannot be mistaken for the real
; artifact. That string reached this line verbatim and makensis refused the
; whole build - "invalid VIProductVersion format, should be X.X.X.X" - on the
; release job, because the suffixed version was invented by the caller and this
; file had no idea a suffix existed.
;
; So the caller passes the numeric form alongside the string: the packager cuts
; the suffix off, and the smoke test passes the release's number with its own
; suffix in the string fields only. NUMERIC_VERSION is the version resource's
; number; MACPAD_VERSION stays the name of the file.
;
; The default below is the version string, which is right for every call that
; passes a plain X.Y.Z - the normal case, including every release build. A
; developer who invokes makensis by hand with a decorated version will get
; makensis's own clear complaint, which names the field and the required format.
!ifndef NUMERIC_VERSION
  !define NUMERIC_VERSION "${MACPAD_VERSION}"
!endif

; VIProductVersion wants four parts; the project numbers releases with three, so
; the fourth is 0 - which is what Windows reads in the Properties sheet.
VIProductVersion "${NUMERIC_VERSION}.0"
VIAddVersionKey /LANG=1033 "ProductName" "${APP_NAME}"
VIAddVersionKey /LANG=1033 "ProductVersion" "${MACPAD_VERSION}"
VIAddVersionKey /LANG=1033 "FileDescription" "${APP_NAME} installer"
VIAddVersionKey /LANG=1033 "FileVersion" "${MACPAD_VERSION}"
VIAddVersionKey /LANG=1033 "CompanyName" "Iulian Duminica"
VIAddVersionKey /LANG=1033 "LegalCopyright" "Copyright (C) 2026 Iulian Duminica. Released under the GNU GPL v3."
VIAddVersionKey /LANG=1033 "OriginalFilename" "MacPad-${MACPAD_VERSION}-win64-Setup.exe"
InstallDir "${INST_DIR_DEFAULT}"
InstallDirRegKey ${REG_ROOT} "${UNINST_KEY}" "InstallLocation"
SetCompressor /SOLID lzma

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "MacPad++ (required)"
  SectionIn RO
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONEXCLAMATION "${APP_NAME} is 64-bit only."
    Abort
  ${EndIf}

  SetOutPath "$INSTDIR"
  File "${MACPAD_EXE}"
  ; MACPAD_ROOT is the macpad folder; package.ps1 passes it as an absolute
  ; path so these resolve whatever the working directory is.
  File "${MACPAD_ROOT}\README.md"
  ; The licence is in the repository root, which is MACPAD_ROOT. It used to be
  ; written ${MACPAD_ROOT}\..\LICENSE, which reaches outside the tree: on a
  ; developer's machine that finds whatever LICENSE sits beside the checkout,
  ; and every installer built here shipped Notepad++'s licence file with
  ; Notepad++'s copyright in it. In CI, where the repository is the root, the
  ; path resolves to nothing and makensis fails. The failure was the useful
  ; part: it exposed that the artifact had never contained this project's terms.
  File "${MACPAD_ROOT}\LICENSE"
  ; The project notice and the plugin clarifications live in COPYING.md since
  ; LICENSE was made the standard text on its own. A user who installs the program
  ; has to receive both: one is the licence, the other says who wrote this and what
  ; the licence covers here.
  File "${MACPAD_ROOT}\COPYING.md"

  ; UI dictionaries: the app looks for a `localization` folder next to the
  ; exe, so set it as the output path rather than relying on /r.
  SetOutPath "$INSTDIR\localization"
  File "${MACPAD_ROOT}\localization\*.json"
  SetOutPath "$INSTDIR"

  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr ${REG_ROOT} "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr ${REG_ROOT} "${UNINST_KEY}" "DisplayVersion" "${MACPAD_VERSION}"
  WriteRegStr ${REG_ROOT} "${UNINST_KEY}" "Publisher" "MacPad++ contributors"
  ; The website Add/Remove Programs shows for this program. It used to be the
  ; site of the program whose layout this one imitates, so a visitor following it
  ; landed on a different project. The same habit once shipped that project's
  ; licence and copyright inside this installer, which is why CI checks these
  ; files for it by name.
  WriteRegStr ${REG_ROOT} "${UNINST_KEY}" "URLInfoAbout" "https://github.com/iulianduminica/macpad-plus-plus"
  WriteRegStr ${REG_ROOT} "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr ${REG_ROOT} "${UNINST_KEY}" "UninstallString" "$INSTDIR\uninstall.exe"
  WriteRegDWORD ${REG_ROOT} "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD ${REG_ROOT} "${UNINST_KEY}" "NoRepair" 1

  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${EXE_NAME}"
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\Uninstall.lnk" "$INSTDIR\uninstall.exe"
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${EXE_NAME}"
SectionEnd

Section "Uninstall"
  RMDir /r "$INSTDIR"
  Delete "$DESKTOP\${APP_NAME}.lnk"
  RMDir /r "$SMPROGRAMS\${APP_NAME}"
  DeleteRegKey ${REG_ROOT} "${UNINST_KEY}"
  ; Settings live in %APPDATA%\MacPad++: tabs, sessions, the keymap, and any
  ; plugin the user installed. Leaving them is the default, so a reinstall brings
  ; them back - the bargain Notepad++ makes. Leaving them *silently* is the other
  ; half of that bargain, and it is the part a person cannot undo: the folder stays
  ; for years, in a place they were never told about. So the uninstaller asks.
  ; The path is in the question, because an offer to delete a folder the user
  ; cannot see is not a decision they can make.
  ; Ask only in an interactive uninstall. NSIS does not show a MessageBox in silent
  ; mode: it answers IDOK, which in the code below means "yes, delete" - so a
  ; silent uninstall, the kind Control Panel's QuietUninstallString and a
  ; deployment script run, would destroy a person's tabs, sessions and plugins
  ; with nobody present to agree to it. A silent uninstall leaves the folder, the
  ; same as every previous version. And a modal dialog is a hung installer on a
  ; machine with no one to dismiss it, which is how this step timed out on CI.
  ${IfNot} ${Silent}
    MessageBox MB_YESNO|MB_ICONQUESTION "Remove the settings folder too? It holds your tabs, sessions, shortcuts and plugins, and every future install reads it.\r\n\r\n$APPDATA\${APP_NAME}" IDNO keep_settings
      RMDir /r "$APPDATA\${APP_NAME}"
    keep_settings:
  ${EndIf}
SectionEnd
