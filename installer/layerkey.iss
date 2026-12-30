; Builds Layerkey-Setup.exe. Both programs and licenses.txt must be in target\release already:
; ISCC /DVersion=0.1.0 installer\layerkey.iss

#if Ver != EncodeVer(6, 7, 1)
  #error "Layerkey is built with Inno Setup 6.7.1. Check a new version before using it."
#endif

[Setup]
AppId={{7E0C2B5D-3F0B-4C86-9B7B-5A1D7C6E4F21}
AppName=Layerkey
AppVersion={#Version}
AppPublisher=Layerkey
OutputDir=..\target\installer
OutputBaseFilename=Layerkey-Setup
; Layerkey sees every key. In Program Files, a program without administrator rights can't replace it.
PrivilegesRequired=admin
DefaultDirName={autopf}\Layerkey
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
; The code below closes Layerkey politely, so it lets go of held keys. Windows would force it.
CloseApplications=no
WizardStyle=modern

[Messages]
FinishedHeadingLabel=Layerkey is ready
FinishedLabel=Its icon is next to the clock. Click it to change your keys.
ClickFinish=

[Tasks]
; Only the first time. An update keeps what was chosen in the tray menu since then.
Name: startup; Description: "Start Layerkey with Windows"; Check: not IsUpdate

[Files]
Source: "..\target\release\layerkey.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\layerkey-editor.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\licenses.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Layerkey"; Filename: "{app}\layerkey.exe"

[Run]
; As the user who started the installer, and without administrator rights.
Filename: "{app}\layerkey.exe"; Parameters: "{code:Options}"; Flags: nowait runasoriginaluser

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{7E0C2B5D-3F0B-4C86-9B7B-5A1D7C6E4F21}_is1';
  StillOpen = 'Layerkey is still open. Close it, also for other people who are signed in, and try again.';
  WM_CLOSE = $0010;

function FindWindow(ClassName, Title: String): HWND;
  external 'FindWindowW@user32.dll stdcall';
{ The same function, for a window without a title. }
function FindClass(ClassName: String; Title: Cardinal): HWND;
  external 'FindWindowW@user32.dll stdcall';

function IsUpdate: Boolean;
begin
  Result := RegKeyExists(HKLM, UninstallKey);
end;

function Options(Param: String): String;
begin
  if WizardIsTaskSelected('startup') then
    Result := '--start-with-windows';
end;

{ Windows doesn't let anyone write to a program that is running. }
function IsClosed(Name: String): Boolean;
var
  Stream: TFileStream;
begin
  Result := True;
  if not FileExists(ExpandConstant('{app}\') + Name) then
    exit;
  try
    Stream := TFileStream.Create(ExpandConstant('{app}\') + Name, fmOpenReadWrite or fmShareDenyNone);
    Stream.Free;
  except
    Result := False;
  end;
end;

{ Asks both programs to close, and waits up to 5 seconds. Never forces them. }
function CloseLayerkey: Boolean;
var
  Window: HWND;
  Tries: Integer;
begin
  Window := FindWindow('Window Class', 'Layerkey');
  if Window <> 0 then
    PostMessage(Window, WM_CLOSE, 0, 0);
  Window := FindClass('LayerkeyEngine', 0);
  if Window <> 0 then
    PostMessage(Window, WM_CLOSE, 0, 0);
  for Tries := 1 to 50 do
  begin
    Result := IsClosed('layerkey.exe') and IsClosed('layerkey-editor.exe');
    if Result then
      exit;
    Sleep(100);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if not CloseLayerkey then
    Result := StillOpen;
end;

{ For everyone who is signed in. A value that starts another program stays. }
procedure RemoveFromStartup;
var
  Users: TArrayOfString;
  I: Integer;
  Command: String;
begin
  if not RegGetSubkeyNames(HKU, '', Users) then
    exit;
  for I := 0 to GetArrayLength(Users) - 1 do
    if RegQueryStringValue(HKU, Users[I] + '\' + RunKey, 'Layerkey', Command)
      and (CompareText(Command, '"' + ExpandConstant('{app}\layerkey.exe') + '"') = 0) then
      RegDeleteValue(HKU, Users[I] + '\' + RunKey, 'Layerkey');
end;

{ The question names the folder, because an administrator's password can belong to someone else. }
procedure OfferToDeleteProfiles;
var
  Folder: String;
  Delete: Boolean;
begin
  Folder := ExpandConstant('{userappdata}\Layerkey');
  if not DirExists(Folder) then
    exit;
  if UninstallSilent then
    Delete := ExpandConstant('{param:deleteprofiles|no}') = 'yes'
  else
    Delete := MsgBox('Also delete your profiles? This can''t be undone.' + #13#10#13#10 + Folder,
      mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES;
  if Delete then
    DelTree(Folder, True, True, True);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if Step = usUninstall then
  begin
    if not CloseLayerkey then
    begin
      SuppressibleMsgBox(StillOpen, mbError, MB_OK, IDOK);
      Abort;
    end;
    RemoveFromStartup;
  end;
  if Step = usPostUninstall then
    OfferToDeleteProfiles;
end;
