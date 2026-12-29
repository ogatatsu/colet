; Colet's installer, for the user alone and without administrator rights. Build it with build.ps1, which
; builds the exe and passes where it is as Exe.

#ifndef Exe
  #error Run installer\build.ps1, which passes the exe as Exe.
#endif
; Cargo.toml's version, which the exe's build script puts in it.
#define Version GetStringFileInfo(Exe, "ProductVersion")
#if Version == ""
  #error The exe holds no version.
#endif

[Setup]
; What an update and the uninstaller know Colet by: never change it.
AppId={{0DCCBAA6-809A-432C-9D60-383CDA5FAEE3}
AppName=Colet
AppVersion={#Version}
AppVerName=Colet {#Version}
AppPublisher=ogatatsu
VersionInfoVersion={#Version}
; The mutex a release Colet holds while it runs (crates/colet/src/instance.rs). Setup and the uninstaller
; ask for it to be closed: Colet itself won't close in the middle of a file operation.
AppMutex=Local\Colet-3f6c2a9e-instance
CloseApplications=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DefaultDirName={localappdata}\Programs\Colet
UsePreviousAppDir=no
DisableDirPage=yes
DisableProgramGroupPage=yes
; By Windows' language each time, as Colet itself is.
ShowLanguageDialog=no
UsePreviousLanguage=no
WizardStyle=modern dynamic
SetupIconFile=..\crates\colet\resources\colet.ico
UninstallDisplayIcon={app}\colet.exe
Compression=lzma2/max
SolidCompression=yes
OutputBaseFilename=colet-{#Version}-setup

[Languages]
; The first is for any language not listed.
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"

[CustomMessages]
en.DeleteSettings=Delete Colet's settings too?%n%nFavorites, saved searches, search filters and each folder's sort order will be lost. Choose No to keep them for the next time you install Colet.
ja.DeleteSettings=Colet の設定も削除しますか？%n%nお気に入り、保存した検索、検索フィルター、フォルダーごとの並び順が失われます。「いいえ」を選ぶと残り、次に Colet をインストールしたときに使えます。
en.SettingsNotDeleted=Some of Colet's settings could not be deleted. They are in:%n%n%1
ja.SettingsNotDeleted=Colet の設定の一部を削除できませんでした。次の場所に残っています。%n%n%1

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "colet.exe"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Colet"; Filename: "{app}\colet.exe"

[Run]
Filename: "{app}\colet.exe"; Description: "{cm:LaunchProgram,Colet}"; Flags: postinstall nowait skipifsilent

[Code]
// Once Colet is gone, asks whether its settings (crates/colet/src/kept_file.rs) go too. They stay
// unless the answer is yes, and a silent uninstall keeps them without asking.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Settings: String;
begin
  if (CurUninstallStep <> usPostUninstall) or UninstallSilent then
    Exit;
  Settings := ExpandConstant('{userappdata}\Colet');
  if not DirExists(Settings) then
    Exit;
  if MsgBox(CustomMessage('DeleteSettings'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) <> IDYES then
    Exit;
  if not DelTree(Settings, True, True, True) then
    MsgBox(FmtMessage(CustomMessage('SettingsNotDeleted'), [Settings]), mbError, MB_OK);
end;
