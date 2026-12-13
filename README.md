<img src="./docs/banner.webp" alt="Umbrage banner">

# Umbrage

[English](./README.md) | [Русский](./README_ru.md)

Umbrage is a cross-platform GUI tool for working with MediaTek SOC-based devices, built on top of the [penumbra](https://github.com/shomykohai/penumbra) v2.0 core.

The project aims to make routine and complex tasks such as bootloader unlocking or flashing as simple and accessible to everyone as possible, eliminating the need to deal with the terminal and scripts.

The main goal of the project is to create an open and strong alternative to existing paid utilities, which will constantly evolve thanks to community support and contributions.

## Features

### Step-by-step and minimalist UX

Unlike classic bulky GSM tools, overloaded with a thousand buttons and unnecessary elements on screen, Umbrage focuses on a clean interface.

The process is built sequentially: the app hides everything irrelevant at the current stage and guides the user through the steps - for example, sequentially requesting the required files _(DA -> AUTH -> PRELOADER)_.

<div style="display: flex; flex-wrap: wrap;">
    <img src="./docs/screenshots/1.png" alt="Umbrage screenshot 1" width="500">
    <img src="./docs/screenshots/2.png" alt="Umbrage screenshot 2" width="500">
    <img src="./docs/screenshots/3.png" alt="Umbrage screenshot 3" width="500">
</div>

### Community templates

Why spend a long time searching for files on the internet when you can use the Umbrage user repository?

It contains a huge database of DA, AUTH, and PRELOADER files, neatly sorted by device and verified by the community. Just specify your device model and pick one of the ready-made templates.

> It works exactly like paid GSM tools, but way cooler, more flexible, and completely free!

<div style="display: flex; flex-wrap: wrap;">
    <img src="./docs/screenshots/4.png" alt="Umbrage screenshot 4" width="500">
    <img src="./docs/screenshots/5.png" alt="Umbrage screenshot 5" width="500">
    <img src="./docs/screenshots/6.png" alt="Umbrage screenshot 6" width="500">
</div>

### Bootloader unlocking

Umbrage uses the [penumbra](https://github.com/shomykohai/penumbra) core as its backend, so all supported exploits (karbonara, kamakiri, HeapB8, etc.) are available right out of the box.

This allows unlocking the bootloader on vulnerable devices with a single click.

<img src="./docs/screenshots/9.png" alt="Umbrage screenshot 9" width="500">

### Writing/Dumping device partitions

Umbrage provides a convenient tool for working with device memory, allowing you to backup (dump) and write individual partitions in just a few clicks.

<img src="./docs/screenshots/8.png" alt="Umbrage screenshot 8" width="500">

### Raw read and write

For advanced users, Umbrage implements the most convenient raw read and write mode among GSM tools. Write and dump device memory blocks at the exact addresses you need!

Even if the DA file doesn't allow writing to partitions, there's a high chance you'll still be able to interact with memory thanks to this feature.

> Test, break, debug!

<img src="./docs/screenshots/13.png" alt="Umbrage screenshot 13" width="500">

### Rebooting into different modes

Reboot your device straight into Normal, Home Screen, Fastboot, Meta, or Test modes in a single click without any extra hassle.

<img src="./docs/screenshots/12.png" alt="Umbrage screenshot 12" width="500">

### Scatter file support

Use the same scatter files and instructions as in SP Flash Tool, straight in Umbrage!

<img src="./docs/screenshots/11.png" alt="Umbrage screenshot 11" width="500">

## Installation

### Linux / macOS

Download the [latest release](https://github.com/progzone122/umbrage/releases), run Umbrage, and simply follow the on-screen instructions!

### Microslop Windows

> ⚠️ **WARNING!**
>
> **Using Windows is strongly NOT recommended!**

Umbrage provides ready-made binaries for Windows, BUT THESE BUILDS ARE NOT THOROUGHLY TESTED!!!

**Making this f\*\*\*ing slop system work properly with MediaTek devices is a souls-like game on hardcore mode.**
So please don't expect me to fix your issues quickly (or at all).

**PLEASE DO NOT USE WINDOWS! ONLY IF YOU'RE A MASOCHIST! DON'T CRY LATER!**

**Since a suitable driver is not installed out of the box on Windows, you need to do it manually.**

Install **WinUSB** once via [Zadig](https://zadig.akeo.ie/):

1. Connect the device in **BROM / Preloader / DA** mode.
2. Open Zadig and select the device's USB interface that appears.
3. Select **WinUSB** as the driver.
4. Install the driver.

**AND DO IT FAST.**

The device may remain in BROM/Preloader mode for only a limited time, after which it simply disappears from the system. So you need to select the right USB interface in Zadig and install the driver while the device is still detected.

After that, Umbrage will be able to access the device **(Probably, depending on the Indians' mood)**.

_Quite simple, isn't it?_

## Contributing

You can contribute to the project in two key ways:

- **The first and most obvious** is direct contribution to Umbrage's development.
- **The second**, no less valuable contribution is developing the [umbrage templates repository](https://github.com/progzone122/umbrage-repo), which plays a very important role in the project and the entire Umbrage ecosystem.

For build instructions and other useful development info, see [CONTRIBUTING.md](./CONTRIBUTING.md)

### Using AI

Artificial intelligence is allowed to be used as an assistant, but you must fully understand every change it makes and take full personal responsibility for it.

PRs written on a "vibe coding" basis _(mindlessly copied and unverified code)_ will be closed without hesitation.

Systematic violations may result in a permanent ban across all Umbrage project repositories.
