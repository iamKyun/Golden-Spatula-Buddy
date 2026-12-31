; Compile using tools/installer.ps1. PAYLOAD contains only the verified portable files.
Unicode true
RequestExecutionLevel user
ManifestDPIAware true
ManifestSupportedOS all
AllowSkipFiles off
SetCompressor /SOLID zlib
SetDatablockOptimize on
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "nsDialogs.nsh"
!include "WordFunc.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "Win\COM.nsh"
!define APP "金铲铲搭子"
!define PRODUCT "Golden Spatula Buddy"
!define EXE "GoldenSpatulaBuddy.exe"
!define REMOVE "Uninstall-GoldenSpatulaBuddy.exe"
!define STAMP ".GoldenSpatulaBuddy.ini"
!define ID "cc.yike.jcchelper"
!define ARP "Software\Microsoft\Windows\CurrentVersion\Uninstall\GoldenSpatulaBuddy"
!define WEBVIEW "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
Var ConfirmedPortable
Var FreshInstall
Var RosterSource
Var RosterField

Name "${APP}"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\GoldenSpatulaBuddy"
BrandingText "${PRODUCT}  ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=2052 "ProductName" "${APP}"
VIAddVersionKey /LANG=2052 "FileDescription" "${APP} 安装程序"
VIAddVersionKey /LANG=2052 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "LegalCopyright" "Golden Spatula Buddy contributors"
!define MUI_ICON "${APPICON}"
!define MUI_UNICON "${APPICON}"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "安装${APP}  ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "只为当前 Windows 账户安装。安装后可在开始菜单打开 AI 教练。$\r$\n$\r$\n请先退出正在运行的搭子。同目录更新会保留个人阵容、接口配置、对局数据和增强模型。$\r$\n$\r$\n首次启动需要联网同步赛季资料。"
!insertmacro MUI_PAGE_WELCOME
!define MUI_DIRECTORYPAGE_TEXT_TOP "首次安装请选择可写的空文件夹。更新请保留原路径。要沿用便携版的本机资料，请选择原程序所在文件夹并确认转换。"
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE ValidateInstall
!insertmacro MUI_PAGE_DIRECTORY
Page custom RosterPage RosterPageLeave
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "启动${APP}"
!define MUI_FINISHPAGE_TEXT "已为当前账户安装${APP}，可从开始菜单打开。$\r$\n$\r$\n以后可在 Windows 的“已安装的应用”中卸载，个人资料将保留在原目录。"
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "在桌面创建快捷方式"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION MakeDesktopLink
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "请先退出${APP}。卸载将移除程序和安装器创建的快捷方式，个人阵容、接口配置、对局数据和增强模型会保留在原目录。"
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
  SetShellVarContext current
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP|MB_OK "需要 64 位 Windows 10 或更高版本。" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  ; The machine-wide WebView2 entry is in the 32-bit registry view.
  SetRegView 32
  ReadRegStr $0 HKLM "${WEBVIEW}" "pv"
  ReadRegStr $1 HKCU "${WEBVIEW}" "pv"
  StrCmp $0 "0.0.0.0" 0 +2
    StrCpy $0 ""
  StrCmp $1 "0.0.0.0" 0 +2
    StrCpy $1 ""
  ${If} $0 == ""
  ${AndIf} $1 == ""
    MessageBox MB_ICONQUESTION|MB_YESNO "未检测到 Microsoft Edge WebView2 运行时。是否打开微软下载页？装好运行时后请重新运行本安装程序。" /SD IDNO IDNO stop
    ExecShell "open" "https://developer.microsoft.com/microsoft-edge/webview2/"
    stop:
    SetErrorLevel 2
    Abort
  ${EndIf}
  SetRegView 64
  ReadRegStr $0 HKCU "${ARP}" "InstallLocation"
  ${If} $0 != ""
    ; NSIS consumes /D= before .onInit. Never redirect an explicit target.
    System::Call 'kernel32::GetCommandLineW() w.r1'
    System::Call 'shlwapi::StrStrIW(w r1, w " /D=") p.r2'
    ${If} $2 P= 0
      StrCpy $INSTDIR "$0"
    ${EndIf}
    ReadRegStr $1 HKCU "${ARP}" "DisplayName"
    ${If} $1 == "${APP}"
      ReadRegStr $6 HKCU "${ARP}" "DisplayVersion"
      Call CheckVersion
    ${EndIf}
  ${EndIf}
FunctionEnd

!macro StopSetup code reason
  MessageBox MB_ICONSTOP|MB_OK "${reason}" /SD IDOK
  SetErrorLevel ${code}
  Abort
!macroend

; Only these paths belong to the application. Do not follow junctions or file
; links into another tree, including during an upgrade or an uninstall.
!macro CheckPath path
  System::Call 'kernel32::GetFileAttributesW(w "${path}") i.r8'
  ${If} $8 != -1
    IntOp $8 $8 & 0x400
    ${If} $8 != 0
      !insertmacro StopSetup 5 "安装目录或程序文件使用了链接。请改用独立的本地文件夹。"
    ${EndIf}
  ${EndIf}
!macroend

!macro CheckPayload action
  !insertmacro ${action} "$INSTDIR\${EXE}"
  !insertmacro ${action} "$INSTDIR\使用说明.md"
  !insertmacro ${action} "$INSTDIR\LICENSE"
  !insertmacro ${action} "$INSTDIR\THIRD-PARTY-NOTICES.txt"
  !insertmacro ${action} "$INSTDIR\NSIS-LICENSE.txt"
  !insertmacro ${action} "$INSTDIR\models\mobilenet.onnx"
  !insertmacro ${action} "$INSTDIR\models\说明.txt"
  !insertmacro ${action} "$INSTDIR\models\LICENSE-Apache-2.0.txt"
!macroend

!macro CheckTree
  !insertmacro CheckPath "$INSTDIR"
  !insertmacro CheckPath "$INSTDIR\models"
  !insertmacro CheckPath "$INSTDIR\${STAMP}"
  !insertmacro CheckPath "$INSTDIR\${REMOVE}"
  !insertmacro CheckPayload CheckPath
!macroend

!macro RequireVacant path
  IfFileExists "${path}" occupied
!macroend

; Only compare canonical x.y.z releases. Each component must fit the WORD
; used in the Windows version resource. Reject ambiguous strings before
; VersionCompare can interpret a prefix, a missing field or a leading zero.
Function CheckVersion
  StrCpy $0 $6
  StrCpy $3 0
  component:
    System::Call 'shlwapi::StrSpnW(w r0, w "0123456789") i.r1'
    ${If} $1 < 1
    ${OrIf} $1 > 5
      Goto invalid
    ${EndIf}
    StrCpy $2 $0 $1
    IntOp $4 $2 + 0
    StrCmp $4 $2 0 invalid
    ${If} $4 > 65535
      Goto invalid
    ${EndIf}
    StrCpy $0 $0 "" $1
    IntOp $3 $3 + 1
    ${If} $3 < 3
      StrCpy $2 $0 1
      StrCmp $2 "." 0 invalid
      StrCpy $0 $0 "" 1
      Goto component
    ${EndIf}
    StrCmp $0 "" 0 invalid
    ${VersionCompare} "$6" "${VERSION}" $0
    ${If} $0 == 1
      !insertmacro StopSetup 9 "已有较新版本 $6，无法用 ${VERSION} 覆盖。请使用 $6 或更新版本的安装包。"
    ${EndIf}
    Return
  invalid:
    !insertmacro StopSetup 9 "无法核对已有程序的版本。请检查安装记录或使用最新版本的安装包。"
FunctionEnd

; Check the neutral Unicode version resource emitted by our Tauri build. Reading
; the resource does not load executable code from the selected directory.
Function ReadProduct
  StrCpy $R6 "$INSTDIR\${EXE}"
  Call ReadProductFile
FunctionEnd

Function ReadProductFile
  StrCpy $5 ""
  StrCpy $6 ""
  System::Call 'version::GetFileVersionInfoSizeW(w R6, p 0) i.r0'
  ${If} $0 <= 0
  ${OrIf} $0 > 1048576
    Return
  ${EndIf}
  System::Alloc $0
  Pop $1
  System::Call 'version::GetFileVersionInfoW(w R6, i 0, i r0, p r1) i.r2'
  ${If} $2 != 0
    System::Call 'version::VerQueryValueW(p r1, w "\StringFileInfo\000004b0\ProductName", *p .r3, *i .r4) i.r2'
    ${If} $2 != 0
    ${AndIf} $4 > 0
    ${AndIf} $4 <= ${NSIS_MAX_STRLEN}
      System::Call '*$3(&w$4 .r5)'
    ${EndIf}
    System::Call 'version::VerQueryValueW(p r1, w "\StringFileInfo\000004b0\ProductVersion", *p .r3, *i .r4) i.r2'
    ${If} $2 != 0
    ${AndIf} $4 > 0
    ${AndIf} $4 <= ${NSIS_MAX_STRLEN}
      System::Call '*$3(&w$4 .r6)'
    ${EndIf}
  ${EndIf}
  System::Free $1
FunctionEnd

Function ValidateInstall
  SetRegView 64
  StrCpy $FreshInstall 0
  StrLen $0 $INSTDIR
  ${If} $0 > 215
    !insertmacro StopSetup 5 "目录太长，请选择更短的路径。"
  ${EndIf}
  System::Call 'shlwapi::PathIsRootW(w "$INSTDIR") i.r0'
  ${If} $0 != 0
    !insertmacro StopSetup 5 "请选择独立的程序目录，不能直接安装到磁盘根目录。"
  ${EndIf}
  !insertmacro CheckTree
  ReadRegStr $0 HKCU "${ARP}" "InstallLocation"
  ReadRegStr $1 HKCU "${ARP}" "UninstallString"
  ReadINIStr $2 "$INSTDIR\${STAMP}" "${ID}" "State"
  ReadRegStr $3 HKCU "${ARP}" "DisplayName"
  ${If} $0 != ""
  ${OrIf} $1 != ""
  ${OrIf} $3 != ""
    ${If} $0 == ""
    ${OrIf} $3 != "${APP}"
      !insertmacro StopSetup 5 "发现同名应用的安装记录，无法确认原安装位置。请先核对 Windows 中已安装的应用。"
    ${EndIf}
    ${If} $0 != $INSTDIR
      !insertmacro StopSetup 4 "已安装在 $0。请使用原路径更新。如需更换目录，请先从系统设置卸载。"
    ${EndIf}
    ${If} $1 != '"$INSTDIR\${REMOVE}"'
    ${OrIf} $2 != "installed"
      !insertmacro StopSetup 5 "安装记录与所选目录不符。请检查原目录，避免覆盖其他文件。"
    ${EndIf}
    ; Recheck right before writing. A manual update may have replaced the
    ; executable without refreshing the Windows registration.
    ReadRegStr $6 HKCU "${ARP}" "DisplayVersion"
    Call CheckVersion
    ${If} ${FileExists} "$INSTDIR\${EXE}"
      Call ReadProduct
      StrCmp $5 "${APP}" 0 occupied
      Call CheckVersion
    ${EndIf}
    Return
  ${EndIf}
  System::Call 'kernel32::GetFileAttributesW(w "$INSTDIR") i.r0'
  StrCmp $0 -1 fresh
  System::Call 'shlwapi::PathIsDirectoryEmptyW(w "$INSTDIR") i.r0'
  ${If} $0 != 0
    Goto fresh
  ${EndIf}
  !insertmacro RequireVacant "$INSTDIR\${REMOVE}"
  ${If} $2 == "preserved"
    ; A previous uninstall kept personal data. No payload may have appeared since.
    !insertmacro CheckPayload RequireVacant
    Return
  ${EndIf}
  !insertmacro RequireVacant "$INSTDIR\${STAMP}"
  !insertmacro RequireVacant "$INSTDIR\NSIS-LICENSE.txt"
  IfFileExists "$INSTDIR\${EXE}" 0 occupied
  IfFileExists "$INSTDIR\models\mobilenet.onnx" 0 occupied
  Call ReadProduct
  StrCmp $5 "${APP}" 0 occupied
  ClearErrors
  FileOpen $0 "$INSTDIR\models\mobilenet.onnx" r
  IfErrors occupied
  FileSeek $0 0 END $1
  FileClose $0
  StrCmp $1 "${MODEL_BYTES}" 0 occupied
  Call CheckVersion
  StrCmp $ConfirmedPortable $INSTDIR vacant
  MessageBox MB_ICONQUESTION|MB_YESNO|MB_DEFBUTTON2 "检测到${APP}便携版 $6。要转换为安装版 ${VERSION} 吗？$\r$\n$\r$\n$INSTDIR$\r$\n$\r$\n将更新程序、基础模型和随附说明，保留个人阵容、接口配置、对局数据和增强模型。以后卸载会移除程序文件。$\r$\n$\r$\n选择“否”可返回并改选空文件夹。" /SD IDNO IDYES approved
    SetErrorLevel 8
    Abort
  approved:
    StrCpy $ConfirmedPortable $INSTDIR
  vacant:
    Return
  fresh:
    StrCpy $FreshInstall 1
    Return
  occupied:
    !insertmacro StopSetup 5 "此目录包含其他文件或无法核对便携版。为避免覆盖，请选择空文件夹。"
FunctionEnd

; Only a fresh installation needs a separate source. The installer records
; the chosen folder, never opens a browser profile or starts the old program.
Function RosterPage
  StrCpy $RosterSource ""
  IfSilent skip
  StrCmp $FreshInstall 1 0 skip
  !insertmacro MUI_HEADER_TEXT "带回自定义阵容（可选）" "以前使用过便携版？选择旧程序所在的文件夹。"
  nsDialogs::Create 1018
  Pop $0
  StrCmp $0 error skip
  ${NSD_CreateLabel} 0 2u 100% 24u "请先退出旧版搭子，再选择包含 ${EXE} 的文件夹。"
  Pop $0
  ${NSD_CreateText} 0 30u 100% 15u ""
  Pop $RosterField
  ${NSD_Edit_SetReadOnly} $RosterField 1
  ${NSD_Edit_SetCueBannerText} $RosterField 1 "未选择，直接安装即可跳过"
  ${NSD_CreateButton} 0 50u 88u 17u "选择旧目录…"
  Pop $0
  ${NSD_OnClick} $0 ChooseRosterSource
  ${NSD_CreateButton} 94u 50u 54u 17u "清除选择"
  Pop $0
  ${NSD_OnClick} $0 ClearRosterSource
  ${NSD_CreateLabel} 0 80u 100% 34u "首次启动后自动导入本赛季的自定义阵容。保留本机已有阵容，旧目录、接口密钥和其他设置保持不变。"
  Pop $0
  ${NSD_CreateLabel} 0 118u 100% 20u "不需要导入时，留空并继续安装。"
  Pop $0
  nsDialogs::Show
  Return
  skip:
    Abort
FunctionEnd

Function ChooseRosterSource
  Pop $0
  nsDialogs::SelectFolderDialog "选择便携版 ${EXE} 所在的文件夹" "$RosterSource"
  Pop $0
  StrCmp $0 error done
  StrCmp $0 "" done
  StrCpy $RosterSource $0
  ${NSD_SetText} $RosterField "$RosterSource"
  done:
FunctionEnd

Function ClearRosterSource
  Pop $0
  StrCpy $RosterSource ""
  ${NSD_SetText} $RosterField ""
FunctionEnd

Function RosterPageLeave
  StrCmp $RosterSource "" done
  StrCmp $RosterSource $INSTDIR invalid
  ; A local drive path only. Reject mapped network drives, UNC paths and
  ; reparse points before reading the executable's version resource.
  StrCpy $0 $RosterSource 2 1
  StrCmp $0 ":\" 0 invalid
  StrCpy $0 $RosterSource 3
  StrCmp $0 $RosterSource invalid
  System::Call 'kernel32::GetDriveTypeW(w r0) i.r1'
  ${If} $1 != 2
  ${AndIf} $1 != 3
    Goto invalid
  ${EndIf}
  StrCpy $R6 "$RosterSource\${EXE}"
  StrCpy $0 $R6
  check_component:
    System::Call 'kernel32::GetFileAttributesW(w r0) i.r1'
    IntOp $1 $1 & 0x400
    StrCmp $1 0 0 invalid
    ${GetParent} "$0" $0
    StrLen $1 $0
    IntCmp $1 3 checked checked check_component
  checked:
  IfFileExists "$RosterSource\${STAMP}" invalid
  IfFileExists "$RosterSource\${REMOVE}" invalid
  Call ReadProductFile
  StrCmp $5 "${APP}" done
  invalid:
    MessageBox MB_ICONEXCLAMATION|MB_OK "找不到可核对的便携版。请选择本机上包含 ${EXE} 的原始文件夹，或清除选择后继续安装。" /SD IDOK
    Abort
  done:
FunctionEnd

!macro CheckWritable path
  ${If} ${FileExists} "${path}"
    ClearErrors
    FileOpen $0 "${path}" a
    IfErrors locked
    FileClose $0
  ${EndIf}
!macroend

!macro CheckClosed installing
  retry:
    !insertmacro CheckPayload CheckWritable
    !insertmacro CheckWritable "$INSTDIR\${STAMP}"
    !if ${installing} = 1
      !insertmacro CheckWritable "$INSTDIR\${REMOVE}"
    !endif
    Goto free
  locked:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "文件正被占用或没有写入权限。请退出${APP}，关闭相关文件后重试。" /SD IDCANCEL IDRETRY retry
    SetErrorLevel 3
    Abort
  free:
!macroend

!macro MakeLink dir key
  ${IfNot} ${FileExists} "${dir}\${APP}.lnk"
    ClearErrors
    CreateShortcut "${dir}\${APP}.lnk" "$INSTDIR\${EXE}"
    ${IfNot} ${Errors}
      WriteRegDWORD HKCU "${ARP}" "${key}" 1
    ${EndIf}
  ${EndIf}
!macroend

!macro SetDestination dir
  SetOutPath "${dir}"
  ${If} ${Errors}
    !insertmacro StopSetup 7 "无法写入程序目录，请检查可用空间和目录写入权限。"
  ${EndIf}
!macroend

Function MakeDesktopLink
  SetOutPath "$INSTDIR"
  !insertmacro MakeLink "$DESKTOP" "DesktopShortcut"
FunctionEnd

Section "安装${APP}"
  SetShellVarContext current
  Call ValidateInstall
  !insertmacro CheckClosed 1
  ClearErrors
  !insertmacro SetDestination "$INSTDIR"
  File "${PAYLOAD}\${EXE}"
  File "${PAYLOAD}\使用说明.md"
  File "${PAYLOAD}\LICENSE"
  File "${PAYLOAD}\THIRD-PARTY-NOTICES.txt"
  File "/oname=NSIS-LICENSE.txt" "${NSISDIR}\COPYING"
  !insertmacro SetDestination "$INSTDIR\models"
  File "${PAYLOAD}\models\mobilenet.onnx"
  File "${PAYLOAD}\models\说明.txt"
  File "${PAYLOAD}\models\LICENSE-Apache-2.0.txt"
  !insertmacro SetDestination "$INSTDIR"
  WriteUninstaller "$INSTDIR\${REMOVE}"
  WriteINIStr "$INSTDIR\${STAMP}" "${ID}" "State" "installed"
  ${If} ${Errors}
    !insertmacro StopSetup 7 "写入程序文件失败，请检查可用空间和目录写入权限。"
  ${EndIf}
  WriteRegStr HKCU "${ARP}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${ARP}" "Publisher" "${PRODUCT}"
  WriteRegStr HKCU "${ARP}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${ARP}" "DisplayIcon" '"$INSTDIR\${EXE}",0'
  WriteRegStr HKCU "${ARP}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${ARP}" "UninstallString" '"$INSTDIR\${REMOVE}"'
  WriteRegStr HKCU "${ARP}" "QuietUninstallString" '"$INSTDIR\${REMOVE}" /S'
  WriteRegDWORD HKCU "${ARP}" "EstimatedSize" ${SIZE_KB}
  WriteRegDWORD HKCU "${ARP}" "NoModify" 1
  WriteRegDWORD HKCU "${ARP}" "NoRepair" 1
  ${If} ${Errors}
    !insertmacro StopSetup 7 "无法在当前 Windows 账户登记卸载信息，请检查权限后重试。"
  ${EndIf}
  !insertmacro MakeLink "$SMPROGRAMS" "StartShortcut"
  IfSilent finish
  ${If} $FreshInstall == 1
  ${AndIf} $RosterSource != ""
    ClearErrors
    WriteRegStr HKCU "${ARP}" "RosterSource" "$RosterSource"
    ${If} ${Errors}
      MessageBox MB_ICONEXCLAMATION|MB_OK "程序已安装，但未保存旧目录。启动搭子后请手动导入自定义阵容。" /SD IDOK
    ${EndIf}
  ${EndIf}
  finish:
  SetErrorLevel 0
SectionEnd

; A user may repoint a shortcut after setup. Never remove the replacement.
Function un.RemoveLink
  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
  ${If} $0 P<> 0
    ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}",.r1)'
    ${If} $1 P<> 0
      ${IPersistFile::Load} $1 '(r9,0).r2'
      ${If} $2 == 0
        ${IShellLink::GetPath} $0 '(.r3,${NSIS_MAX_STRLEN},0,4).r2'
        ${If} $2 == 0
        ${AndIf} $3 == "$INSTDIR\${EXE}"
          Delete "$9"
        ${EndIf}
      ${EndIf}
      ${IUnknown::Release} $1 ""
    ${EndIf}
    ${IUnknown::Release} $0 ""
  ${EndIf}
FunctionEnd

!macro RemoveFile path
  Delete "${path}"
!macroend

Section "Uninstall"
  SetShellVarContext current
  SetRegView 64
  !insertmacro CheckTree
  ReadRegStr $0 HKCU "${ARP}" "InstallLocation"
  ReadRegStr $1 HKCU "${ARP}" "UninstallString"
  ReadINIStr $2 "$INSTDIR\${STAMP}" "${ID}" "State"
  ReadRegStr $3 HKCU "${ARP}" "DisplayName"
  ${If} $0 != $INSTDIR
  ${OrIf} $1 != '"$INSTDIR\${REMOVE}"'
  ${OrIf} $2 != "installed"
  ${OrIf} $3 != "${APP}"
    !insertmacro StopSetup 6 "安装位置已改变或记录不匹配。请核对原目录并使用系统设置里的卸载入口。"
  ${EndIf}
  !insertmacro CheckClosed 0
  ReadRegDWORD $0 HKCU "${ARP}" "StartShortcut"
  ${If} $0 == 1
    StrCpy $9 "$SMPROGRAMS\${APP}.lnk"
    Call un.RemoveLink
  ${EndIf}
  ReadRegDWORD $0 HKCU "${ARP}" "DesktopShortcut"
  ${If} $0 == 1
    StrCpy $9 "$DESKTOP\${APP}.lnk"
    Call un.RemoveLink
  ${EndIf}
  ClearErrors
  !insertmacro CheckPayload RemoveFile
  ${If} ${Errors}
    !insertmacro StopSetup 7 "部分文件未能移除。请关闭相关程序后重新卸载。"
  ${EndIf}
  SetOutPath "$TEMP"
  Delete "$INSTDIR\${REMOVE}"
  Delete "$INSTDIR\${STAMP}"
  DeleteRegKey HKCU "${ARP}"
  ; Never recursively remove user data, profiles, WebView storage or model packs.
  RMDir "$INSTDIR\models"
  RMDir "$INSTDIR"
  ${If} ${FileExists} "$INSTDIR\*.*"
    WriteINIStr "$INSTDIR\${STAMP}" "${ID}" "State" "preserved"
  ${EndIf}
SectionEnd
