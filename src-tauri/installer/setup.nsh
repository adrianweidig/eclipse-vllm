!include "nsDialogs.nsh"
!include "LogicLib.nsh"
Var EclipseTarget
Var EclipseAgent
Var EclipseTargetBox
Var EclipseAgentBox

; Run after file installation. All selections are enums. The assistant is
; never logged in, installed or invoked without an in-app user action.
!macro NSIS_HOOK_PREFINISHPAGE
  Page custom EclipseOptions EclipseSelection
  !undef MUI_FINISHPAGE_RUN_FUNCTION
  !define MUI_FINISHPAGE_RUN_FUNCTION EclipseFirstRun
!macroend

Function EclipseOptions
  Call SkipIfPassive
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}
  ${If} $LANGUAGE == 1031
    !insertmacro MUI_HEADER_TEXT "Eclipse einrichten" "Wähle die Verbindung und optional einen KI-Assistenten."
    ${NSD_CreateLabel} 0 2u 100% 12u "Verbindung wählen oder vom Assistenten ermitteln lassen"
    Pop $0
  ${Else}
    !insertmacro MUI_HEADER_TEXT "Set up Eclipse" "Choose a connection and an optional CLI assistant."
    ${NSD_CreateLabel} 0 2u 100% 12u "Choose a connection or let the assistant identify it"
    Pop $0
  ${EndIf}
  ${NSD_CreateDropList} 0 17u 100% 90u ""
  Pop $EclipseTargetBox
  ${NSD_CB_AddString} $EclipseTargetBox "AI-assisted setup  /  KI-Erkennung"
  ${NSD_CB_AddString} $EclipseTargetBox "Windows + WSL 2"
  ${NSD_CB_AddString} $EclipseTargetBox "RTX Spark N1X  /  ASUS ProArt"
  ${NSD_CB_AddString} $EclipseTargetBox "SSH  /  DGX Spark  /  Linux"
  ${NSD_CB_AddString} $EclipseTargetBox "vLLM API  +  Docker / systemd"
  ReadRegStr $1 HKLM "HARDWARE\DESCRIPTION\System\CentralProcessor\0" "ProcessorNameString"
  StrCpy $2 $1 20
  ${If} $2 == "NVIDIA RTX Spark N1X"
    ${NSD_CB_SelectString} $EclipseTargetBox "RTX Spark N1X  /  ASUS ProArt"
  ${Else}
    ${NSD_CB_SelectString} $EclipseTargetBox "Windows + WSL 2"
  ${EndIf}
  ${NSD_CreateLabel} 0 47u 100% 12u "Setup assistant  /  Setup-Assistent"
  Pop $0
  ${NSD_CreateDropList} 0 62u 100% 90u ""
  Pop $EclipseAgentBox
  ${NSD_CB_AddString} $EclipseAgentBox "Manual  /  Manuell"
  ${NSD_CB_AddString} $EclipseAgentBox "OpenAI Codex"
  ${NSD_CB_AddString} $EclipseAgentBox "Claude Code"
  ${NSD_CB_SelectString} $EclipseAgentBox "Manual  /  Manuell"
  ${If} $LANGUAGE == 1031
    ${NSD_CreateLabel} 0 94u 100% 49u "Beim ersten Start kannst du dich über die offizielle CLI anmelden und den Auftrag prüfen. Bestehende Profile bleiben erhalten. Die Auswahl ist später änderbar."
  ${Else}
    ${NSD_CreateLabel} 0 94u 100% 49u "On first launch, sign in with the official CLI and review the setup brief. Existing profiles are preserved. You can change these choices later."
  ${EndIf}
  Pop $0
  nsDialogs::Show
FunctionEnd

Function EclipseSelection
  StrCpy $EclipseTarget "wsl"
  ${NSD_GetText} $EclipseTargetBox $0
  ${If} $0 == "AI-assisted setup  /  KI-Erkennung"
    StrCpy $EclipseTarget "assisted"
  ${ElseIf} $0 == "SSH  /  DGX Spark  /  Linux"
    StrCpy $EclipseTarget "ssh"
  ${ElseIf} $0 == "RTX Spark N1X  /  ASUS ProArt"
    StrCpy $EclipseTarget "spark"
  ${ElseIf} $0 == "vLLM API  +  Docker / systemd"
    StrCpy $EclipseTarget "endpoint"
  ${EndIf}
  StrCpy $EclipseAgent "manual"
  ${NSD_GetText} $EclipseAgentBox $0
  ${If} $0 == "OpenAI Codex"
    StrCpy $EclipseAgent "codex"
  ${ElseIf} $0 == "Claude Code"
    StrCpy $EclipseAgent "claude"
  ${EndIf}
FunctionEnd

Function EclipseFirstRun
  nsis_tauri_utils::RunAsUser "$INSTDIR\eclipse-vllm.exe" "--target=$EclipseTarget --assistant=$EclipseAgent --language=$LANGUAGE"
FunctionEnd
