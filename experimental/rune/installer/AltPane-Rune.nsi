Target amd64-unicode
Unicode true
RequestExecutionLevel user
ManifestDPIAware true
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "WordFunc.nsh"

!define PRODUCT "AltPane Rune"
!define DIR "$LOCALAPPDATA\Programs\${PRODUCT}"
!define APP "AltPane-Rune.exe"
!define ARP "Software\Microsoft\Windows\CurrentVersion\Uninstall\AltPaneRune"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
!define QUIT_EVENT "Local\AltPaneRune.QuitForSetup.v1"
!define MUI_ICON "../../../src/AltPane/Assets/app.ico"
!define MUI_UNICON "${MUI_ICON}"

Name "${PRODUCT} ${VERSION}"
OutFile "${OUTPUT}"
InstallDir "${DIR}"
BrandingText "AltPane Rune  ·  Windows x64"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${PRODUCT}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "AltPane Rune Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "© AltPane contributors"

!define MUI_WELCOMEPAGE_TEXT "$(Welcome)"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP}"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

LangString Welcome ${LANG_SIMPCHINESE} "将为当前用户安装或更新 AltPane Rune ${VERSION}，并在开始菜单创建快捷方式。$\r$\n$\r$\n已有设置和使用记录会保留。安装时会请求正在运行的 Rune 版正常退出，等待文件操作完成。$\r$\n$\r$\n如果你使用的是 0.4 或更早的便携版，请先在面板按 Ctrl+Q 退出。"
LangString Welcome ${LANG_ENGLISH} "Install or update AltPane Rune ${VERSION} for this user and create a Start menu shortcut.$\r$\n$\r$\nSettings and usage history are preserved. Setup asks Rune to exit after pending file operations finish.$\r$\n$\r$\nIf running portable version 0.4 or earlier, press Ctrl+Q in the panel first."
LangString Busy ${LANG_SIMPCHINESE} "请等待文件操作完成并退出 AltPane Rune 后重试。可在面板按 Ctrl+Q 退出。"
LangString Busy ${LANG_ENGLISH} "Wait for file operations to finish, quit AltPane Rune with Ctrl+Q in its panel, then retry."
LangString Conflict ${LANG_SIMPCHINESE} "另一个 AltPane Rune 安装或卸载程序正在运行。"
LangString Conflict ${LANG_ENGLISH} "Another AltPane Rune setup or uninstall is running."
LangString Newer ${LANG_SIMPCHINESE} "已经安装了更新的 AltPane Rune 版本，已取消安装。"
LangString Newer ${LANG_ENGLISH} "A newer version of AltPane Rune is already installed."
LangString Failed ${LANG_SIMPCHINESE} "无法完成安装。请确认当前用户有写入权限且磁盘空间充足。"
LangString Failed ${LANG_ENGLISH} "Installation failed. Check disk space and write permissions."
LangString un.Failed ${LANG_SIMPCHINESE} "部分文件或注册表项无法移除。请关闭占用的文件，检查权限后重新运行卸载程序。"
LangString un.Failed ${LANG_ENGLISH} "Some files or registry entries could not be removed. Close open files, check permissions and retry uninstall."

!macro Init PREFIX
Function ${PREFIX}.onInit
  SetShellVarContext current
  SetRegView 64
  ; A fixed target for upgrades and removal, even with /D or _?= overrides.
  StrCpy $INSTDIR "${DIR}"
  System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\AltPaneRune.Setup.v1") p.r0 ?e'
  Pop $1
  ${If} $0 == 0
  ${OrIf} $1 == 183
    MessageBox MB_ICONSTOP|MB_OK "$(Conflict)" /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}
  ; Keep the mutex handle until process exit.
  ReadRegStr $0 HKCU "${ARP}" "DisplayVersion"
  ${If} $0 != ""
    ${VersionCompare} "$0" "${VERSION}" $1
    ${If} $1 == 1
      MessageBox MB_ICONSTOP|MB_OK "$(Newer)" /SD IDOK
      SetErrorLevel 3
      Abort
    ${EndIf}
  ${EndIf}
FunctionEnd

Function ${PREFIX}CloseRune
  ; Open only the app's own per-session event. Never kill a process or
  ; interrupt an active copy/move. Close our handle before each recheck.
  retry:
  System::Call 'kernel32::OpenEventW(i 2, i 0, w "${QUIT_EVENT}") p.r0'
  ${If} $0 != 0
    System::Call 'kernel32::SetEvent(p r0)'
    System::Call 'kernel32::CloseHandle(p r0)'
    StrCpy $1 100
    wait:
    Sleep 100
    System::Call 'kernel32::OpenEventW(i 2, i 0, w "${QUIT_EVENT}") p.r0'
    ${If} $0 != 0
      System::Call 'kernel32::CloseHandle(p r0)'
      IntOp $1 $1 - 1
      IntCmp $1 0 busy wait wait
    ${EndIf}
  ${EndIf}
  ; Pre-0.5 portable copies have no setup event. Do not send WM_CLOSE,
  ; which would only hide the window and leave the old shortcuts active.
  FindWindow $0 "RuneWindow" "${PRODUCT}"
  StrCmp $0 0 done
  busy:
  MessageBox MB_ICONEXCLAMATION|MB_RETRYCANCEL "$(Busy)" /SD IDCANCEL IDRETRY retry
  SetErrorLevel 4
  Abort
  done:
FunctionEnd
!macroend
!insertmacro Init ""
!insertmacro Init "un."

Section "AltPane Rune"
  Call CloseRune
  ClearErrors
  SetOutPath "$INSTDIR"
  IfErrors failed
  ; Extract beside the live executable. A failed extraction or locked file
  ; must not truncate the previously installed program.
  GetTempFileName $2 "$INSTDIR"
  IfErrors failed
  File "/oname=$2" "${EXE}"
  IfErrors cleanup
  File "../../../LICENSE"
  File "../THIRD-PARTY-NOTICES.txt"
  File "../README.md"
  File "../preview.png"
  IfErrors cleanup
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  IfErrors cleanup
  replace:
  System::Call 'kernel32::MoveFileExW(w r2, w "$INSTDIR\${APP}", i 9) i.r0'
  ${If} $0 == 0
    MessageBox MB_ICONEXCLAMATION|MB_RETRYCANCEL "$(Busy)" /SD IDCANCEL IDRETRY replace
    Delete "$2"
    SetErrorLevel 5
    Abort
  ${EndIf}

  ReadRegStr $0 HKCU "${RUN}" "AltPaneRune"
  ClearErrors
  ${If} $0 != ""
    WriteRegStr HKCU "${RUN}" "AltPaneRune" '"$INSTDIR\${APP}" --background'
  ${EndIf}
  CreateShortcut "$SMPROGRAMS\${PRODUCT}.lnk" "$INSTDIR\${APP}"
  WriteRegStr HKCU "${ARP}" "DisplayName" "${PRODUCT}"
  WriteRegStr HKCU "${ARP}" "Publisher" "kurlez"
  WriteRegStr HKCU "${ARP}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${ARP}" "DisplayIcon" '"$INSTDIR\${APP}",0'
  WriteRegStr HKCU "${ARP}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${ARP}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${ARP}" "NoModify" 1
  WriteRegDWORD HKCU "${ARP}" "NoRepair" 1
  IfErrors failed
  WriteRegStr HKCU "${ARP}" "DisplayVersion" "${VERSION}"
  IfErrors failed
  Return
  cleanup:
  Delete "$2"
  failed:
  MessageBox MB_ICONSTOP|MB_OK "$(Failed)" /SD IDOK
  SetErrorLevel 6
  Abort
SectionEnd

Section "Uninstall"
  Call un.CloseRune
  SetOutPath "$TEMP"
  retry:
  ClearErrors
  Delete "$INSTDIR\${APP}"
  ${If} ${Errors}
    MessageBox MB_ICONEXCLAMATION|MB_RETRYCANCEL "$(Busy)" /SD IDCANCEL IDRETRY retry
    SetErrorLevel 5
    Abort
  ${EndIf}
  ReadRegStr $0 HKCU "${RUN}" "AltPaneRune"
  ClearErrors
  ${If} $0 == '"$INSTDIR\${APP}" --background'
    DeleteRegValue HKCU "${RUN}" "AltPaneRune"
  ${EndIf}
  Delete "$SMPROGRAMS\${PRODUCT}.lnk"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\preview.png"
  IfErrors failed
  ReadRegStr $0 HKCU "${ARP}" "InstallLocation"
  ${If} $0 == "$INSTDIR"
    ClearErrors
    DeleteRegKey HKCU "${ARP}"
    IfErrors failed
  ${EndIf}
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Return
  failed:
  MessageBox MB_ICONSTOP|MB_OK "$(un.Failed)" /SD IDOK
  SetErrorLevel 6
  Abort
SectionEnd
