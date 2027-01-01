## About

gmpublished is a web-view free fork of [gmpublisher](https://github.com/WilliamVenner/gmpublisher), built with [Iced](https://iced.rs/).

On top of the features offered by (and thanks to) gmpublisher, it includes full in-app preview tools for models, code, materials and audio. Click [here](#compared-to-gmpublisher) for a more detailed comparison.

## Installation

| Platform     | Method           |
| ------------ | ---------------- |
| Windows      | Download and run the **.msi** from the latest [release](https://github.com/charles-mills/gmpublished/releases). |
| macOS        | Download and run the **.dmg** from the latest [release](https://github.com/charles-mills/gmpublished/releases). |
| Linux        | Download a **.appimage**, **.deb**, or the binary from the latest [release](https://github.com/charles-mills/gmpublished/releases). |

A Nix flake is available for macOS and Linux. For example, to build and run the app without installing:

```
nix run github:charles-mills/gmpublished
```

Arch Linux users can install from the AUR:

```
yay -S gmpublished-bin
```

## Compared to gmpublisher

### UI Framework

gmpublished is implemented in [Iced](https://iced.rs/), and so doesn't require a system or bundled web-view. This is mostly relevant to Linux users; there are no additional dependencies to install, and a self-contained AppImage is available at ~8MB. Regardless, the app has first-class support for Windows, Linux and macOS.

### In-app Previewer

All addons can be previewed in the app, including their models, textures, sounds, and code.

### UI and Navigation

All navigation and app control happens in the sidebar to give more space to content. You can continue to access settings, search, and the various pages from the sidebar.

| Shortcut       | Action              |
| -------------- | ------------------- |
| **CTRL / ⌘ ,** | Settings            |
| **CTRL / ⌘ F** | Addon Search        |
| **CTRL / ⌘ K** | File Search         |
| **CTRL / ⌘ O** | Open GMA            |
| **CTRL / ⌘ 1** | My Workshop         |
| **CTRL / ⌘ 2** | Installed Addons    |
| **CTRL / ⌘ 3** | Downloader          |
| **CTRL / ⌘ 4** | Addon Size Analyzer |

### Additionals

- Drag & drop an addon from anywhere into the Downloader tab.
- Installed addons are updated as you remove or subscribe to addons.
- App themes, including auto OS theme setting.
- Full addon descriptions with BBCode rendering.
- Much more!
