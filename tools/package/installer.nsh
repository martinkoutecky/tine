; What Tauri's installer for Windows does in our way (app/tauri.conf.json, "installerHooks").

; A file that can't be written is tried again or ends it: a program of two versions helps nobody
AllowSkipFiles off

; Without the account's own folder there is no place to propose, and "Next" would do nothing
!define MUI_CUSTOMFUNCTION_GUIINIT TineHasAPlace
Function TineHasAPlace
  ${If} $LOCALAPPDATA == ""
    MessageBox MB_OK|MB_ICONSTOP "Windows names no folder for programs of this account (Local AppData), so Tine Next can't be installed here. Sign in to Windows as yourself and start this again."
    Quit
  ${EndIf}
FunctionEnd

; Nothing can be written over a program that runs. Tauri would let Windows end it, by force if it takes long or has a
; question open. So its windows are asked to close, as by their cross, after which Tine saves and ends; it is never killed.
!macro TineIsClosed
  Push $0 ; half seconds since the windows were asked
  Push $1 ; whether he has said yes
  Push $2
  Push $3
  Push $4
  Push $5
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    StrCpy $0 0
    StrCpy $1 0
    ${Do}
      ClearErrors
      FileOpen $2 "$INSTDIR\${MAINBINARYNAME}.exe" a
      ${IfNot} ${Errors}
        FileClose $2
        ${ExitDo}
      ${EndIf}
      ${If} $0 = 0
        nsis_tauri_utils::FindProcess "${MAINBINARYNAME}.exe"
        Pop $2
        ${If} $2 = 0 ; else something else holds the file, such as a virus scanner: that passes
        ${AndIf} $1 = 0
        ${AndIf} $PassiveMode <> 1
          StrCpy $1 1
          ${If} ${Cmd} `MessageBox MB_OKCANCEL|MB_ICONINFORMATION "${PRODUCTNAME} is open. Press OK to close it; what you wrote is saved first." /SD IDOK IDCANCEL`
            Abort "${PRODUCTNAME} is open. Nothing was changed."
          ${EndIf}
        ${EndIf}
        !insertmacro TineCloses
      ${EndIf}
      Sleep 500
      IntOp $0 $0 + 1
      ${If} $0 > 120
        StrCpy $0 0
        ${If} ${Cmd} `MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${PRODUCTNAME} is still open. Look whether it asks you something, or close it yourself; then press Retry." /SD IDCANCEL IDCANCEL`
          Abort "${PRODUCTNAME} is still open. Nothing was changed."
        ${EndIf}
      ${EndIf}
    ${Loop}
  ${EndIf}
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
!macroend

; WM_CLOSE to each window of the program that lies here. Those that nobody sees, or without a title, are
; the system's and the window library's own, and no cross of theirs could be pressed
!macro TineCloses
  StrCpy $2 0
  ${Do}
    FindWindow $2 "" "" 0 $2
    ${If} $2 = 0
      ${ExitDo}
    ${EndIf}
    System::Call 'user32::GetWindowText(p r2, t .r3, i ${NSIS_MAX_STRLEN})'
    System::Call 'user32::IsWindowVisible(p r2) i .r4'
    ${If} $3 != ""
    ${AndIf} $4 <> 0
      System::Call 'user32::GetWindowThreadProcessId(p r2, *i .r3)'
      System::Call 'kernel32::OpenProcess(i 0x1000, i 0, i r3) p .r4' ; only to ask for its name
      StrCpy $3 ""
      StrCpy $5 ${NSIS_MAX_STRLEN}
      System::Call 'kernel32::QueryFullProcessImageName(p r4, i 0, t .r3, *i r5)'
      System::Call 'kernel32::CloseHandle(p r4)'
      ${If} $3 == "$INSTDIR\${MAINBINARYNAME}.exe"
        System::Call 'user32::PostMessage(p r2, i 0x10, p 0, p 0)'
      ${EndIf}
    ${EndIf}
  ${Loop}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro TineIsClosed
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro TineIsClosed
!macroend

; Tauri keeps its folder and language for a next time; who takes it away wants nothing left but his notes and Tine's own history of them
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegKey HKCU "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty HKCU "${MANUKEY}"
  ${EndIf}
!macroend

; The last page comes by itself. Reached by a press of "Next" through accessibility, it would run inside that press, and
; Windows drops a second one on the same button meanwhile: "Finish" would be dead for a screen reader
!macro NSIS_HOOK_PREFINISHPAGE
  !undef MUI_FINISHPAGE_NOAUTOCLOSE
!macroend
