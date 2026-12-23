# Installation and FAQ

## Install on Windows

Download the Windows x64 offline installer from the [latest release](https://github.com/anatamien/APIO-GRAPH-/releases/latest) and run it. Choose English or Russian. Setup installs for the current user, adds a Start menu entry and registers `.aph` projects.

The distribution target is Windows 10/11 x64. The published installer does not target Windows 7, ARM64 or macOS. A tested macOS or Linux distribution is not provided. Enterprise policies can restrict software installation.

Microsoft's WebView2 offline installer is included. Initial installation can run without internet access. End users do not need to download WebView2 separately or install Node.js, Rust, Visual Studio, CMake or a scientific runtime.

## Run without installing

Download the portable ZIP for Windows x64 from the [latest release](https://github.com/anatamien/APIO-GRAPH-/releases/latest). Extract the entire archive, then run `apio-graph.exe`. WebView2 Evergreen must already be installed. Preferences and recovery data still use your Windows profile.

## Installer signature and integrity

The published Windows installer is not Authenticode-signed. Windows may show an unknown-publisher or SmartScreen prompt. Verify its SHA-256 against `SHA256SUMS.txt` from the same release. A checksum verifies file integrity and is not a publisher signature.

In PowerShell, replace the example filename with the installer you downloaded.

```powershell
Get-FileHash .\APIO-GRAPH-installer.exe -Algorithm SHA256
```

Release checks do not establish clean-Windows installation, every enterprise policy or every display-scaling configuration. The recorded scope is in [interface verification](16-COMPACT-UI.md).

## First use

Open the application and choose the interface language. Start a new graph, import TXT/CSV/TSV measurements or open an [example APH project](22-EXAMPLES.md). Follow the [user guide](USER_GUIDE.md) to edit the graph, save the project and export a figure.

## Does APIO GRAPH require an account or subscription?

No account, subscription or cloud service is required. Processing and project storage are local. The application source code is published under [GPL-3.0-only](../LICENSE).

## Can I prepare figures from CSV data?

Import numerical TXT/CSV/TSV data, edit axes, curves and annotations, then export SVG, PNG or JPEG with size and DPI settings. Review the exported file and the publication's figure requirements before submission.

Source measurements and derived results are separate. Screen detail reduction does not replace the source arrays used by calculations, saved projects or final exports.

## Can I use diffraction or spectroscopy data?

You can plot X–Y measurements exported as supported text or table data and use the documented signal and peak-fitting operations. The experimental diffraction module also imports supported TXT/RASX scans and uses user-supplied CIF models. This does not establish general instrument raw-file support or automatic phase identification. Read the [diffraction assumptions and limits](15-FULL-PROFILE-ANALYSIS.md).

## Can I open Origin projects?

Experimental viewing and partial transfer are available for documented supported profiles and objects. Full OPJU decoding, complete appearance and analytical compatibility are not established. Unsupported content can remain archived without becoming editable. See [Origin compatibility](11-ORIGIN-COMPATIBILITY.md).

## Why does export ask about a font?

Scientific text uses Courier New. System fonts are not redistributed. If the font is unavailable, export requires an explicit choice to use a system monospace substitute. Review the resulting layout when using a substitute.

## Can I keep using older APH projects?

Older supported APH projects remain readable. New document capabilities may require a newer reader, so older application versions may reject a newly saved project. A multi-tab workspace saves its data and current edits in one portable `.aph` file. See [the workspace contract](12-APH-WORKSPACE.md).

## Licenses

The application code license does not apply to your scientific datasets or exported figures. Third-party components retain their own [notices](THIRD_PARTY_NOTICES.md) and [license texts](licenses/README.md). Microsoft WebView2 is a separately licensed Microsoft component supplied through its unmodified offline installer. System fonts are not included.
