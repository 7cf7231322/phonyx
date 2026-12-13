<div align="center">

# Phonyx

**Un client Discord natif pour Windows, en Rust, avec 26 plugins en plus.**<br>
Phonyx est un fork de [Gravecord 0.6.0](https://github.com/LoreanXavier/gravecord) : même socle Rust + GPUI, sans
Electron, sans moteur de navigateur, avec le catalogue Vencord/Equicord d'origine plus 26 plugins repris de
[Nightcord](https://nightcord.st/) et d'Illegalcord, retravaillés pour tenir dans un client natif.

<a href="https://github.com/7cf7231322/phonyx/actions"><img src="https://img.shields.io/badge/Actions-build%20phonyx.exe-5865F2?style=for-the-badge&logo=github&logoColor=white" alt="GitHub Actions"></a>
<a href="https://discord.gg/ojailbreaks"><img src="https://img.shields.io/badge/Serveur%20Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Serveur Discord"></a>

![Platform](https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-2b2b2b?style=flat-square)
![Built with](https://img.shields.io/badge/Rust%20%2B%20GPUI-2b2b2b?style=flat-square&logo=rust&logoColor=white)
![License](https://img.shields.io/badge/license-GPL--3.0--or--later-2b2b2b?style=flat-square)

</div>

> [!WARNING]
> Phonyx est un client Discord non officiel, maintenu par une personne sur son temps libre. Ce n'est pas un produit
> Discord, et l'usage d'un client tiers est contraire aux conditions d'utilisation de Discord : le compte est à toi,
> le risque aussi.

## En quoi c'est Phonyx et plus Gravecord

Phonyx reprend toute la base de Gravecord et y ajoute :

- Le nom, le logo flamme et le thème `phonyx.theme.css`.
- 26 plugins supplémentaires venus de Nightcord et d'Illegalcord, réécrits en Rust natif (pas de patch webpack) :
  - **Rangée du micro** : AntiMoveDeco.
  - **Panneau en bas à gauche** : EventLogs, HypeSquadChanger, VoiceServerInfo.
  - **Clic droit sur un salon ou une conversation** : ChannelWallpaper, LiveWallpaper, SaveVideos, AiSummarizer.
  - **Clic droit sur une conversation privée** : ExportDM.
  - **Clic droit sur une personne** : CopyProfileId, FriendsSince.
  - **Clic droit sur un serveur** : BoostCounts, ClanSwitcher.
  - **Barre de message** : QuickMessages, SelfDestruct, StreamProof, VoiceDictation.
  - **Toujours actifs quand allumés** : AntiNickname, AutoUnmute, NoCaps, ScamLinkDetector, ScreenShareAlert,
    SmoothType, StatusCycler, TypingFriends, ZeroWidthSanitizer.
- 18 descriptions de plugins réécrites en français, avec l'endroit exact où cliquer.
- AntiMoveDeco limité aux salons où **tu** as la permission « Déplacer des membres » : ce n'est pas un contournement
  de modérateurs, c'est un maintien dans un vocal que tu administres.
- StreamProof couvre aussi l'aperçu d'un message cité en réponse.
- Binaire renommé `phonyx.exe` et données sous `%LOCALAPPDATA%\phonyx`.

Ce qui n'a **pas** été repris, par choix : envoi en masse, usurpation, surveillance d'autres utilisateurs, copie de
serveurs, manipulation de jetons de compte, contournement de la modération.

## Récupérer un build

### Depuis l'Action GitHub

1. Ouvre l'onglet [**Actions**](https://github.com/7cf7231322/phonyx/actions).
2. Choisis le dernier run **build phonyx.exe** réussi sur la branche `phonix`.
3. Télécharge l'artefact `phonyx-<sha>.zip`.
4. Dézippe et lance `phonyx.exe`.

Les artefacts expirent au bout de 14 jours ; relance le workflow à la main (**Run workflow** sur la page de l'action)
si tu arrives trop tard.

### Compiler toi-même

Sur Windows, avec Rust 1.98.1, NASM et LLVM (pour `libclang`) installés :

```powershell
cargo build --release -p gravecord
```

Le binaire sort à `target\release\phonyx.exe`. Le script local `C:\phx\build.ps1` (du mainteneur) règle
`RUSTUP_TOOLCHAIN`, le `PATH` NASM et `LIBCLANG_PATH` à sa place.

## Branches

- **`phonix`** : la branche de travail Phonyx, avec tout le renommage, la CI et les plugins ajoutés.
- **`plugins`** : coupée pour n'avoir que les nouveaux plugins (sans le renommage Phonyx), pour une éventuelle
  contribution en amont.
- **`main`** : laissée comme on l'a trouvée.

## Crédits et licence

- **Gravecord** par [LoreanXavier](https://github.com/LoreanXavier/gravecord), sous GPL-3.0-or-later. Phonyx hérite
  de cette licence.
- Les plugins ajoutés viennent de **Nightcord** et de **Illegalcord**, également sous GPL-3.0-or-later. Chaque
  plugin porté nomme son fichier source d'origine dans l'en-tête du module Rust.
- GPUI par [Zed Industries](https://github.com/zed-industries/zed), sous Apache-2.0.

Phonyx est publié sous **GPL-3.0-or-later**. Voir `LICENSE`.
