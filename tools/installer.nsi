; Compile using tools/installer.ps1. PAYLOAD contains only the verified portable files.
Unicode true
RequestExecutionLevel user
ManifestDPIAware true
ManifestSupportedOS all
AllowSkipFiles off
SetCompressor /SOLID zlib
SetDatablockOptimize on
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "WordFunc.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "Win\COM.nsh"
!define APP "金铲铲搭子"
!define PRODUCT "Golden Spatula Buddy"
!define EXE "GoldenSpatulaBuddy.exe"
!define REMOVE "Uninstall-GoldenSpatulaBuddy.exe"
!define STAGED_REMOVE "remove.exe"
!define STAMP ".GoldenSpatulaBuddy.ini"
!define ID "cc.yike.jcchelper"
!define ARP "Software\Microsoft\Windows\CurrentVersion\Uninstall\GoldenSpatulaBuddy"
!define WEBVIEW "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
Var ConfirmedPortable
Var UpdateRoot
Var UpdatePID
Var UpdateAccepted
Var UpdateFailure
Var UpdateStage
Var OutputRoot
Var SetupVersionOrder

Name "${APP}"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\GoldenSpatulaBuddy"
BrandingText "${PRODUCT}  ${VERSION}"
VIProductVersion "${VERSION_CORE}.0"
VIAddVersionKey /LANG=2052 "ProductName" "${APP}"
VIAddVersionKey /LANG=2052 "FileDescription" "${APP} 安装程序"
VIAddVersionKey /LANG=2052 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "LegalCopyright" "Golden Spatula Buddy contributors"
!define MUI_ICON "${APPICON}"
!define MUI_UNICON "${APPICON}"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "安装${APP}  ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "只为当前 Windows 账户安装。安装后可在开始菜单打开 AI 教练。$\r$\n$\r$\n请先退出正在运行的搭子。同目录更新会保留个人阵容、接口配置、对局数据和手动安装的模型。$\r$\n$\r$\n识别模型已内置，首次启动需要联网同步赛季资料。"
!insertmacro MUI_PAGE_WELCOME
!define MUI_DIRECTORYPAGE_TEXT_TOP "首次安装请选择可写的空文件夹。更新请保留原路径。要沿用便携版的本机资料，请选择原程序所在文件夹并确认转换。"
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE ValidateInstall
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "启动${APP}"
!define MUI_FINISHPAGE_TEXT_LARGE
!define MUI_FINISHPAGE_TEXT "已安装${APP}。卸载后个人资料仍保留在原目录。$\r$\n$\r$\n换目录沿用阵容时，请取消勾选下方的启动选项。将旧目录的 profile\rosters.json 复制到新目录的 profile 文件夹后再启动。已有同名文件请先备份，两份阵容不会自动合并。"
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "在桌面创建快捷方式"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION MakeDesktopLink
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "请先退出${APP}。卸载将移除程序和安装器创建的快捷方式，个人阵容、接口配置、对局数据和手动安装的模型会保留在原目录。"
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

!macro StopSetup code reason
  !ifndef __UNINSTALL__
    ${If} $UpdateRoot != ""
      StrCpy $UpdateFailure "${reason}"
      Call ReportUpdateFailure
    ${EndIf}
  !endif
  MessageBox MB_ICONSTOP|MB_OK "${reason}" /SD IDOK
  SetErrorLevel ${code}
  Abort
!macroend

; Only the explicit app handoff can request a restart. A bare /S, inherited
; environment or a package launched by an older client keeps normal behavior.
Function ReadUpdateRequest
  ${GetParameters} $0
  System::Call 'kernel32::GetCommandLineW() w.r1'
  System::Call 'shlwapi::StrStrIW(w r1, w "/BUDDYUPDATE") p.r2'
  ${If} $2 P= 0
    Return
  ${EndIf}
  System::Call 'shlwapi::StrStrIW(w r1, w " /D=") p.r2'
  ${If} $2 P<> 0
    !insertmacro StopSetup 4 "应用内更新不能指定其他安装目录。"
  ${EndIf}
  IfSilent +2
    Goto invalid
  StrCmpS $0 "/S /BUDDYUPDATE" 0 invalid
  ReadEnvStr $UpdateRoot "BUDDY_UPDATE_ROOT"
  ReadEnvStr $UpdatePID "BUDDY_UPDATE_PID"
  StrCmp $UpdateRoot "" invalid
  StrCpy $0 $UpdatePID
  System::Call 'shlwapi::StrSpnW(w r0, w "0123456789") i.r1'
  StrLen $2 $UpdatePID
  ${If} $1 != $2
  ${OrIf} $1 < 1
  ${OrIf} $1 > 10
    Goto invalid
  ${EndIf}
  IntFmt $0 "%u" $UpdatePID
  StrCmp $0 "0" invalid
  StrCmp $0 $UpdatePID 0 invalid
  Return
  invalid:
    !insertmacro StopSetup 10 "无法核对更新请求，请在应用中重新检查更新。"
FunctionEnd

Function .onInit
  SetShellVarContext current
  Call ReadUpdateRequest
  StrCpy $6 "${VERSION}"
  Call VersionOrder
  StrCpy $SetupVersionOrder $7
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
  ${If} $UpdateRoot != ""
    ${If} $0 == ""
      !insertmacro StopSetup 5 "没有找到当前账户的安装记录。"
    ${ElseIf} $0 != $UpdateRoot
      !insertmacro StopSetup 4 "更新请求与安装目录不符。"
    ${EndIf}
  ${EndIf}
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

; Only these paths belong to the application. Do not follow junctions or file
; links into another tree, including during an upgrade or an uninstall.
!macro CheckNode path expected
  System::Call 'kernel32::GetFileAttributesW(w "${path}") i.r8'
  ${If} $8 != -1
    ; Reject both links and a file occupying a directory (or the reverse)
    ; before any regular install overwrites the EXE or an update signals it.
    IntOp $8 $8 & 0x410
    ${If} $8 != ${expected}
      !insertmacro StopSetup 5 "安装路径含链接或同名文件冲突。请核对 ${path} 后重试。"
    ${EndIf}
  ${EndIf}
!macroend

!macro CheckPath path
  !insertmacro CheckNode "${path}" 0
!macroend

!macro CheckDirectory path
  !insertmacro CheckNode "${path}" 16
!macroend

!include "${PAYLOAD}\builtin.nsh"

!macro SupportFiles action prefix
  !insertmacro BuiltinFiles ${action} "${prefix}"
  !insertmacro ${action} "${prefix}LICENSE"
  !insertmacro ${action} "${prefix}THIRD-PARTY-NOTICES.txt"
  !insertmacro ${action} "${prefix}NSIS-LICENSE.txt"
  !insertmacro ${action} "${prefix}models\mobilenet.onnx"
  !insertmacro ${action} "${prefix}models\说明.txt"
  !insertmacro ${action} "${prefix}models\LICENSE-Apache-2.0.txt"
!macroend

!macro CheckPayload action
  !insertmacro ${action} "$INSTDIR\${EXE}"
  !insertmacro SupportFiles ${action} "$INSTDIR\"
!macroend

!macro CheckTree
  !insertmacro CheckDirectory "$INSTDIR"
  !insertmacro CheckDirectory "$INSTDIR\models"
  !insertmacro CheckDirectory "$INSTDIR\models\builtin"
  !insertmacro CheckPath "$INSTDIR\${STAMP}"
  !insertmacro CheckPath "$INSTDIR\${REMOVE}"
  !insertmacro CheckPayload CheckPath
!macroend

!macro RequireVacant path
  IfFileExists "${path}" occupied
!macroend

; Parse setup, registry and EXE versions identically. Each numeric component
; must fit a Windows WORD. The fourth comparison field orders channels only
; within the same x.y.z and is never written to the Windows version resource.
Function VersionOrder
  StrCpy $0 $6
  StrCpy $3 0
  StrCpy $7 ""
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
    StrCpy $7 "$7$2."
    StrCpy $0 $0 "" $1
    IntOp $3 $3 + 1
    ${If} $3 < 3
      StrCpy $2 $0 1
      StrCmp $2 "." 0 invalid
      StrCpy $0 $0 "" 1
      Goto component
    ${EndIf}
    ${If} $0 S== "-alpha"
      StrCpy $1 0
    ${ElseIf} $0 S== "-beta"
      StrCpy $1 1
    ${ElseIf} $0 == ""
      StrCpy $1 2
    ${Else}
      Goto invalid
    ${EndIf}
    StrCpy $7 "$7$1"
    Return
  invalid:
    !insertmacro StopSetup 9 "无法核对已有程序的版本。请检查安装记录或使用最新版本的安装包。"
FunctionEnd

Function CheckVersion
  Call VersionOrder
  ${VersionCompare} "$7" "$SetupVersionOrder" $0
  ${If} $0 == 1
    !insertmacro StopSetup 9 "已有较新版本 $6，无法用 ${VERSION} 覆盖。请使用 $6 或更新版本的安装包。"
  ${EndIf}
FunctionEnd

; Check the neutral Unicode version resource emitted by our Tauri build.
; $9 is the original or staged program directory. This does not load its code.
Function ReadProduct
  StrCpy $5 ""
  StrCpy $6 ""
  System::Call 'version::GetFileVersionInfoSizeW(w "$9\${EXE}", p 0) i.r0'
  ${If} $0 <= 0
  ${OrIf} $0 > 1048576
    Return
  ${EndIf}
  System::Alloc $0
  Pop $1
  System::Call 'version::GetFileVersionInfoW(w "$9\${EXE}", i 0, i r0, p r1) i.r2'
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
  ${If} $UpdateRoot != ""
    ${If} $0 == ""
    ${OrIfNot} ${FileExists} "$INSTDIR\${EXE}"
    ${OrIfNot} ${FileExists} "$INSTDIR\${REMOVE}"
      !insertmacro StopSetup 5 "没有找到原安装记录或程序文件，请打开下载目录手动修复。"
    ${EndIf}
    ${If} $UpdateRoot != $INSTDIR
    ${OrIf} $UpdateRoot != $0
      !insertmacro StopSetup 4 "原安装位置已改变，请重新检查更新。"
    ${EndIf}
  ${EndIf}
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
      StrCpy $9 $INSTDIR
      Call ReadProduct
      StrCmp $5 "${APP}" 0 occupied
      Call CheckVersion
    ${EndIf}
    Return
  ${EndIf}
  System::Call 'kernel32::GetFileAttributesW(w "$INSTDIR") i.r0'
  StrCmp $0 -1 vacant
  System::Call 'shlwapi::PathIsDirectoryEmptyW(w "$INSTDIR") i.r0'
  ${If} $0 != 0
    Return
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
  StrCpy $9 $INSTDIR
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
  MessageBox MB_ICONQUESTION|MB_YESNO|MB_DEFBUTTON2 "检测到${APP}便携版 $6。要转换为安装版 ${VERSION} 吗？$\r$\n$\r$\n$INSTDIR$\r$\n$\r$\n将更新程序、内置模型和随附说明，保留个人阵容、接口配置、对局数据和手动安装的模型。以后卸载会移除程序文件。$\r$\n$\r$\n选择“否”可返回并改选空文件夹。" /SD IDNO IDYES approved
    SetErrorLevel 8
    Abort
  approved:
    StrCpy $ConfirmedPortable $INSTDIR
  vacant:
    Return
  occupied:
    !insertmacro StopSetup 5 "此目录包含其他文件或无法核对便携版。为避免覆盖，请选择空文件夹。"
FunctionEnd

!macro CheckWritable path
  ${If} ${FileExists} "${path}"
    ClearErrors
    FileOpen $0 "${path}" a
    IfErrors locked
    FileClose $0
  ${EndIf}
!macroend

; A reader may allow writes while denying rename/delete. Probe both rights
; before replacing any staged file. OPEN_EXISTING never creates missing files.
!macro CheckReplace path
  ${If} ${FileExists} "${path}"
    System::Call 'kernel32::CreateFileW(w "${path}", i 0x40010000, i 7, p 0, i 3, i 0x200000, p 0) p.r0'
    ${If} $0 P= -1
      Goto locked
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r0)'
  ${EndIf}
!macroend

!macro CheckClosed installing
  retry:
    !if ${installing} = 1
      ${If} $UpdateRoot != ""
        !insertmacro CheckPayload CheckReplace
        !insertmacro CheckReplace "$INSTDIR\${REMOVE}"
        Goto free
      ${EndIf}
    !endif
    !insertmacro CheckPayload CheckWritable
    !insertmacro CheckWritable "$INSTDIR\${STAMP}"
    !if ${installing} = 1
      !insertmacro CheckWritable "$INSTDIR\${REMOVE}"
    !endif
    Goto free
  locked:
    !if ${installing} = 1
      ${If} $UpdateRoot != ""
        !insertmacro StopSetup 3 "文件正被占用或没有写入权限。请关闭相关程序后重新运行已下载的安装包。"
      ${EndIf}
    !endif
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

Function CheckInstallClosed
  !insertmacro CheckClosed 1
FunctionEnd

; Keep an open handle to the verified process until it exits naturally. Never
; terminate an application, reuse a PID after exit or infer identity by name.
Function AcceptUpdate
  StrCpy $0 $UpdatePID
  System::Call 'kernel32::OpenProcess(i 0x101000, i 0, i r0) p.r1'
  ${If} $1 P= 0
    Goto invalid
  ${EndIf}
  System::Call 'kernel32::QueryFullProcessImageNameW(p r1, i 0, w .r2, *i ${NSIS_MAX_STRLEN}) i.r3'
  ${If} $3 == 0
  ${OrIf} $2 != "$INSTDIR\${EXE}"
    Goto close
  ${EndIf}
  System::Call 'kernel32::OpenEventW(i 0x100002, i 0, w "Local\GoldenSpatulaBuddy.Update.$UpdatePID") p.r2'
  ${If} $2 P= 0
    Goto close
  ${EndIf}
  System::Call 'kernel32::SetEvent(p r2) i.r3'
  StrCmp $3 0 cancel
  ; A match that started during extraction can still cancel the handoff.
  ; Recheck the manual-reset event even when the process just exited.
  StrCpy $4 120
  wait:
    System::Call 'kernel32::WaitForSingleObject(p r1, i 250) i.r3'
    System::Call 'kernel32::WaitForSingleObject(p r2, i 0) i.r5'
    StrCmp $5 0 0 cancel
    IntOp $4 $4 - 1
    ${If} $3 == 258
    ${AndIf} $4 > 0
      Goto wait
    ${EndIf}
  System::Call 'kernel32::CloseHandle(p r2)'
  System::Call 'kernel32::CloseHandle(p r1)'
  StrCpy $UpdateAccepted 1
  ${If} $3 != 0
    !insertmacro StopSetup 3 "原程序未能及时退出，已取消更新。请退出应用后再打开已下载的安装包。"
  ${EndIf}
  Return
  cancel:
    System::Call 'kernel32::CloseHandle(p r2)'
  close:
    System::Call 'kernel32::CloseHandle(p r1)'
  invalid:
    !insertmacro StopSetup 10 "无法确认发起更新的程序，请在应用中重试。"
FunctionEnd

!macro RemoveFile path
  Delete "${path}"
!macroend

; Only files created by this invocation may be cleaned up. Never recursively
; delete a staging directory, even after a partially extracted package.
Function CleanStage
  StrCmp $UpdateStage "" done
  SetOutPath "$TEMP"
  System::Call 'kernel32::GetFileAttributesW(w "$UpdateStage") i.r8'
  IntOp $8 $8 & 0x400
  StrCmp $8 0 0 done
  System::Call 'kernel32::GetFileAttributesW(w "$UpdateStage\models") i.r8'
  ${If} $8 != -1
    IntOp $8 $8 & 0x400
    StrCmp $8 0 0 done
  ${EndIf}
  System::Call 'kernel32::GetFileAttributesW(w "$UpdateStage\models\builtin") i.r8'
  ${If} $8 != -1
    IntOp $8 $8 & 0x400
    StrCmp $8 0 0 done
  ${EndIf}
  !insertmacro SupportFiles RemoveFile "$UpdateStage\"
  Delete "$UpdateStage\${EXE}"
  Delete "$UpdateStage\${STAGED_REMOVE}"
  RMDir "$UpdateStage\models\builtin"
  RMDir "$UpdateStage\models"
  RMDir "$UpdateStage"
  StrCpy $UpdateStage ""
  done:
FunctionEnd

Function ReportUpdateFailure
  Call CleanStage
  ; Before accepting, the app stays open and reports the setup exit code.
  ; Afterwards it is no longer available, so show a single actionable error.
  ${If} $UpdateAccepted == 1
    StrCpy $UpdateAccepted 0
    MessageBox MB_ICONSTOP|MB_OK "$UpdateFailure"
  ${EndIf}
FunctionEnd

Function .onInstFailed
  ${If} $UpdateRoot != ""
    StrCpy $UpdateFailure "更新未完成。请确认磁盘空间及写入权限，重新运行已下载的安装包。"
    Call ReportUpdateFailure
  ${EndIf}
FunctionEnd

; Extract onto the installation volume. Each rename either replaces its
; destination or leaves the existing file intact. Publish the executable last.
!macro CheckStaged relative
  System::Call 'kernel32::GetFileAttributesW(w "$UpdateStage\${relative}") i.r8'
  IntOp $8 $8 & 0x410
  ${If} $8 != 0
    !insertmacro StopSetup 7 "更新临时文件不完整或位置已改变，请重新运行已下载的安装包。"
  ${EndIf}
!macroend

!macro CheckSize relative bytes
  ClearErrors
  FileOpen $0 "$UpdateStage\${relative}" r
  IfErrors invalid
  FileSeek $0 0 END $1
  FileClose $0
  IfErrors invalid
  StrCmp $1 "${bytes}" 0 invalid
!macroend

Function CheckStage
  !insertmacro CheckDirectory "$UpdateStage"
  !insertmacro CheckDirectory "$UpdateStage\models"
  !insertmacro CheckDirectory "$UpdateStage\models\builtin"
  !insertmacro SupportFiles CheckStaged ""
  !insertmacro CheckStaged "${STAGED_REMOVE}"
  !insertmacro CheckStaged "${EXE}"
  StrCpy $9 $UpdateStage
  Call ReadProduct
  StrCmp $5 "${APP}" 0 invalid
  StrCmpS $6 "${VERSION}" 0 invalid
  !insertmacro CheckSize "models\mobilenet.onnx" ${MODEL_BYTES}
  !insertmacro CheckBuiltinSizes
  Return
  invalid:
    !insertmacro StopSetup 7 "更新临时文件与安装包不符。请重新下载更新。"
FunctionEnd

!macro PromoteAs staged relative
  System::Call 'kernel32::MoveFileExW(w "$UpdateStage\${staged}", w "$INSTDIR\${relative}", i 9) i.r0'
  ${If} $0 == 0
    !insertmacro StopSetup 7 "无法替换 ${relative}。请关闭相关程序，重新运行已下载的安装包。"
  ${EndIf}
!macroend

!macro PromoteFile relative
  !insertmacro PromoteAs "${relative}" "${relative}"
!macroend

!macro InstallBuiltin relative
  File "${PAYLOAD}\${relative}"
!macroend

Section "安装${APP}"
  SetShellVarContext current
  Call ValidateInstall
  StrCpy $OutputRoot $INSTDIR
  ${If} $UpdateRoot != ""
    ClearErrors
    GetTempFileName $0 "$INSTDIR"
    ${IfNot} ${Errors}
      Delete "$0"
      System::Call 'kernel32::CreateDirectoryW(w r0, p 0) i.r1'
      ${If} $1 != 0
        StrCpy $UpdateStage $0
      ${EndIf}
    ${EndIf}
    ${If} $UpdateStage == ""
      !insertmacro StopSetup 7 "无法创建更新临时目录，请检查磁盘空间和安装目录权限。"
    ${EndIf}
    StrCpy $OutputRoot $UpdateStage
  ${Else}
    Call CheckInstallClosed
  ${EndIf}
  ClearErrors
  !insertmacro SetDestination "$OutputRoot"
  File "${PAYLOAD}\${EXE}"
  File "${PAYLOAD}\LICENSE"
  File "${PAYLOAD}\THIRD-PARTY-NOTICES.txt"
  File "/oname=NSIS-LICENSE.txt" "${NSISDIR}\COPYING"
  !insertmacro SetDestination "$OutputRoot\models"
  File "${PAYLOAD}\models\mobilenet.onnx"
  File "${PAYLOAD}\models\说明.txt"
  File "${PAYLOAD}\models\LICENSE-Apache-2.0.txt"
  !insertmacro SetDestination "$OutputRoot\models\builtin"
  !insertmacro BuiltinFiles InstallBuiltin ""
  !insertmacro SetDestination "$OutputRoot"
  ; Keep the temporary uninstall path under MAX_PATH for 215-character installs.
  ${If} $UpdateRoot != ""
    WriteUninstaller "$OutputRoot\${STAGED_REMOVE}"
  ${Else}
    WriteUninstaller "$OutputRoot\${REMOVE}"
    WriteINIStr "$INSTDIR\${STAMP}" "${ID}" "State" "installed"
  ${EndIf}
  ${If} ${Errors}
    !insertmacro StopSetup 7 "写入程序文件失败，请检查可用空间和目录写入权限。"
  ${EndIf}
  ${If} $UpdateRoot != ""
    Call CheckStage
    Call AcceptUpdate
    Call ValidateInstall
    Call CheckStage
    Call CheckInstallClosed
    ClearErrors
    !insertmacro SetDestination "$INSTDIR\models\builtin"
    !insertmacro SetDestination "$INSTDIR"
    !insertmacro SupportFiles PromoteFile ""
    !insertmacro PromoteAs "${STAGED_REMOVE}" "${REMOVE}"
    !insertmacro PromoteFile "${EXE}"
    Call CleanStage
  ${EndIf}
  ClearErrors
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
  ; The path is unchanged on upgrades. Refresh this one item in the Shell
  ; without rewriting pinned links or flushing the system-wide icon cache.
  ; SHCNE_UPDATEITEM, SHCNF_PATHW | SHCNF_FLUSHNOWAIT.
  System::Call 'shell32::SHChangeNotify(i 0x2000, i 0x3005, w "$INSTDIR\${EXE}", p 0)'
  ${If} $UpdateRoot == ""
    !insertmacro MakeLink "$SMPROGRAMS" "StartShortcut"
  ${Else}
    System::Call 'kernel32::SetEnvironmentVariableW(w "BUDDY_UPDATE_ROOT", p 0)'
    System::Call 'kernel32::SetEnvironmentVariableW(w "BUDDY_UPDATE_PID", p 0)'
    ClearErrors
    SetOutPath "$INSTDIR"
    Exec '"$INSTDIR\${EXE}"'
    ${If} ${Errors}
      !insertmacro StopSetup 11 "已安装 ${VERSION}，但无法自动启动。请从原目录手动打开${APP}。"
    ${EndIf}
  ${EndIf}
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
  RMDir "$INSTDIR\models\builtin"
  RMDir "$INSTDIR\models"
  RMDir "$INSTDIR"
  ${If} ${FileExists} "$INSTDIR\*.*"
    WriteINIStr "$INSTDIR\${STAMP}" "${ID}" "State" "preserved"
  ${EndIf}
SectionEnd
