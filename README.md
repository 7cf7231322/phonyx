<div align="center">

<img src="docs/media/icon.svg" width="96" alt="Logo Phonyx">

# Phonyx

**Discord, en natif. Rapide, léger, et sous ton contrôle.**

Un client Discord pour Windows écrit en Rust : pas d'Electron, pas de navigateur caché derrière l'interface,
plus de 300 plugins intégrés et aucune télémétrie.

[**⬇ Télécharger Phonyx**](https://github.com/7cf7231322/phonyx/releases/latest) ·
[Site web](https://7cf7231322.github.io/phonyx/) ·
[Serveur Discord](https://discord.gg/64qmjWtW3u) ·
[Confidentialité](PRIVACY.md) ·
[Liste des plugins](PLUGINS.md)

![Windows 10 / 11](https://img.shields.io/badge/Windows-10%20%2F%2011-2b2b2b?style=flat-square)
![Rust + GPUI](https://img.shields.io/badge/Rust%20%2B%20GPUI-2b2b2b?style=flat-square&logo=rust&logoColor=white)
![GPL-3.0-or-later](https://img.shields.io/badge/licence-GPL--3.0--or--later-2b2b2b?style=flat-square)

</div>

> [!WARNING]
> Phonyx est un client Discord **non officiel**, maintenu par une personne sur son temps libre. Ce n'est pas un
> produit Discord, et Discord interdit les clients tiers dans ses conditions d'utilisation. Ton compte reste le tien,
> et le risque aussi.

## Installer

1. Va sur la page des [**releases**](https://github.com/7cf7231322/phonyx/releases/latest).
2. Télécharge **`phonyx-setup.exe`** et lance-le. Un clic suffit : Phonyx s'installe, crée son raccourci et
   démarre.
3. Connecte-toi à Discord. C'est tout.

Phonyx vérifie lui-même les mises à jour. Chaque mise à jour est **signée** : l'application refuse d'installer un
fichier que la clé de Phonyx n'a pas signé.

Tu préfères ne rien installer ? Télécharge `phonyx-portable.zip`, dézippe-le où tu veux et lance `phonyx.exe`.
Le dossier `app` doit rester à côté du programme.

## Ce que tu y gagnes

- **Léger.** Pas de moteur de navigateur : l'interface est dessinée nativement.
- **Plus de 300 plugins** du catalogue Vencord et Equicord, réécrits en Rust et intégrés au client. Chacun est
  éteint tant que tu ne l'allumes pas, dans *Réglages → Plugins*.
- **26 plugins en plus**, ajoutés par Phonyx (voir plus bas).
- **Pas de pistage.** Phonyx n'envoie pas les événements d'analyse que le client officiel envoie. Il n'a pas de
  serveur à lui et ne collecte rien.
- **Ton jeton est protégé.** Il vit dans le Gestionnaire d'informations d'identification de Windows, jamais dans un
  fichier de réglages, un journal ou une sauvegarde.

Le détail de ce qui part vers Discord et de ce qui reste sur ton PC est dans [PRIVACY.md](PRIVACY.md).

## Les plugins ajoutés par Phonyx

- **Rangée du micro** : AntiMoveDeco.
- **Panneau en bas à gauche** : EventLogs, HypeSquadChanger, VoiceServerInfo.
- **Clic droit sur un salon ou une conversation** : ChannelWallpaper, LiveWallpaper, SaveVideos, AiSummarizer.
- **Clic droit sur une conversation privée** : ExportDM.
- **Clic droit sur une personne** : CopyProfileId, FriendsSince.
- **Clic droit sur un serveur** : BoostCounts, ClanSwitcher.
- **Barre de message** : QuickMessages, SelfDestruct, StreamProof, VoiceDictation.
- **Toujours actifs quand ils sont allumés** : AntiNickname, AutoUnmute, NoCaps, ScamLinkDetector,
  ScreenShareAlert, SmoothType, StatusCycler, TypingFriends, ZeroWidthSanitizer.

AntiMoveDeco ne marche que dans les salons où **tu** as la permission « Déplacer des membres » : ce n'est pas un
contournement des modérateurs. StreamProof masque aussi l'aperçu d'un message cité pendant un partage d'écran.

Ce que Phonyx **refuse** de faire, par choix : envoi en masse, usurpation d'identité, surveillance d'autres
personnes, copie de serveurs, manipulation de jetons de compte, contournement de la modération.

## Questions fréquentes

**Est-ce que je risque un bannissement ?** Oui, c'est possible : Discord n'autorise pas les clients tiers. Ne
l'utilise pas sur un compte auquel tu tiens à tout prix.

**Où sont mes données ?** Dans `%LOCALAPPDATA%\phonyx` : réglages, thèmes, journaux. Supprime ce dossier pour tout
effacer. Désinstaller Phonyx ne touche pas à ton compte Discord.

**Phonyx démarre sur « les fichiers du programme sont incomplets ».** Le dossier `app\assets` doit se trouver à
côté de `phonyx.exe`. Avec l'installateur, ça n'arrive pas ; avec le zip portable, dézippe tout le dossier.

**Et Linux ou macOS ?** Pas pour l'instant : Phonyx est un client Windows. Un portage demande un vrai travail et
ne sera annoncé que lorsqu'il fonctionne.

**Je veux de l’aide ou signaler un bug.** Rejoins le [serveur Discord](https://discord.gg/64qmjWtW3u) ou ouvre une [issue](https://github.com/7cf7231322/phonyx/issues) en décrivant ce que
tu as fait et ce que tu as vu. Ne colle jamais ton jeton Discord dans une issue.

## Pour les développeurs

Compiler toi-même, sur Windows, avec Rust 1.98.1, NASM et LLVM (`libclang`) :

```powershell
cargo build --release -p phonyx
```

Le binaire sort dans `target\release\phonyx.exe`. Pour fabriquer l'installateur et le zip portable :

```powershell
cargo xtask package --portable-zip
```

L'intégration continue (GitHub Actions, *build phonyx.exe*) compile et signe l'installateur à chaque envoi sur
`main`. Quand tu pousses un tag `v*`, elle publie l'installateur et le zip portable dans la release.

### Branches

- **`main`** : la branche principale de Phonyx, avec le renommage, la CI et les plugins ajoutés.
- **`plugins`** : seulement les nouveaux plugins, sans le renommage, pour une éventuelle contribution en amont.

## Crédits et licence

Phonyx est un fork de [Gravecord](https://github.com/LoreanXavier/gravecord) 0.6.0 par LoreanXavier, sous
GPL-3.0-or-later, dont il reprend le socle Rust et GPUI.

- Les plugins ajoutés viennent de **Nightcord** et d'**Illegalcord**, aussi sous GPL-3.0-or-later. Chaque plugin
  porté nomme son fichier d'origine dans l'en-tête de son module Rust.
- GPUI est de [Zed Industries](https://github.com/zed-industries/zed), sous Apache-2.0.

Phonyx est publié sous **GPL-3.0-or-later**. Voir [LICENSE](LICENSE).
