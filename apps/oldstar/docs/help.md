# OldStar help

OldStar turns an old tablet or phone into a remote control, with nothing to install on it: the
PC running OldStar serves a web page on the local network, and the tablet opens it in its
browser. From that page you control a **Yamaha CL/QL** or **Midas M32 / Behringer X32** console,
the buttons of **CueStar** and **JingleStar**, and you can see (and touch) **PC windows** such as
Lake Controller. A console is optional: without one, OldStar only offers the Apps and Windows
tabs.

## Getting started

1. Start OldStar on the PC. On first launch, Windows asks to allow OldStar through the firewall:
   accept, otherwise tablets cannot reach it.
2. Connect the tablet to the same network (Wi-Fi) as the PC.
3. On the tablet, open the browser and type the address shown in large type in the
   **Connection** tab (for example `http://192.168.1.20:8080/`), or scan the **QR code**.
4. At the top right of the page, **Online** (green) means the tablet is talking to the PC.
5. In **Settings** (gear), choose the language, the console (or **None**) and its IP address, then
   **Save**.

Tip: in Safari, **Share → Add to Home Screen** adds OldStar like an app; it then opens full
screen, without the address bar.

Supported devices: iOS 9 and later (iPad 2, iPad 3, iPad mini 1, iPhone 4S, iPod touch 5) and
Android 4.4 and later (stock browser or Chrome).

## Typical setup

The control PC is wired to the Dante network (switch) and connected to the console's
**NETWORK** port through a USB-Ethernet adapter. It broadcasts the tablets' Wi-Fi itself with
its hotspot (**Connection** tab): tablets join it by scanning the QR code, then open the page in
their browser, with nothing to install.

![PC on the Dante network and on the console, tablet on the PC's Wi-Fi](../../../docs/schemas/oldstar-installation-en.png)

The Dante cable also gives Windows a connection to share: the mobile hotspot starts even
without Internet. In **Settings → Console**, the console's IP address is the one on the
adapter's network.

## The PC window

### Top bar

| Item | Purpose |
|---|---|
| **Connection** | Address to type on the tablet, QR code, console and device status |
| **Log** | Every OldStar message, time-stamped |
| Gear | **Settings**, in a separate window: language, page port, console, wireless mics, Wi-Fi hotspot |
| Book | Opens this help (**F1** key) |
| **Quit** | Stops OldStar |

Closing the window stops OldStar: tablets then show **Offline**.

### Connection

- The address to type on the tablet, in large type, and its **QR code**.
- **Copy address** and **Open the page on this PC** (check the page without a tablet).
- **Network adapter**: if the PC has several (Wi-Fi, cable, virtual adapter…), pick the one on
  the tablet's network. **Refresh addresses** after plugging in a cable.
- Console status (connected or offline, model) and the number of connected devices.
- **Wi-Fi hotspot from this PC**: with no router, the PC creates a Wi-Fi network for the
  tablets. **Start hotspot**, then scan the **Join this Wi-Fi** QR code with the tablet (iOS 11
  and Android 10 or later; otherwise type the name and password shown). The page address
  switches to this network by itself.
  - **Windows**: uses Windows **Mobile hotspot**. It needs a connection to share (Ethernet or
    Wi-Fi), even without Internet; with no connection at all, Windows refuses. The PC usually
    gets 192.168.137.1.
  - **Linux**: NetworkManager creates the network (no other connection needed). The Wi-Fi card
    usually leaves the network it was on. PC address: 10.42.0.1.
  - **macOS**: Apple does not let an app create a hotspot. The button opens **Settings >
    Sharing > Internet Sharing**, to set up by hand (it also needs another connection to share).

### Log

Start-up, addresses, devices connecting, console, errors, touches received. **Copy** copies the
whole log to the clipboard (useful to report a problem), **Clear** empties it. It is also
written to `oldstar.log`, in the settings folder. Log messages are in French.

### Settings

The gear in the top bar opens the settings in a separate window.

| Setting | Purpose |
|---|---|
| Language | English or French, for this window and for the tablet page |
| Page port | HTTP port of the page (8080 by default) |
| Console | **None**, Yamaha CL/QL/DM3 or Midas M32 / X32 |
| IP address and port | Where to reach the console |
| Model (Yamaha) | **Detected**: channels and mixes taken from the model the console reports; or a preset (QL1, QL5, CL1, CL3, CL5, **DM3**: 16 channels and 6 mixes); or **Custom** |
| PC windows | The page may show any open window, or only the shortcuts |
| Wireless mics | Receivers shown in the Mics tab: brand, IP address, port (0 = default), box to enable it |
| Companion | **Companion** tab on the page, address of the Companion PC (empty: this PC) and port of its web interface (8000 by default) |
| Wi-Fi hotspot | Network name, password (at least 8 characters), 2.4 GHz (old tablets), start at launch, stop on close, Wi-Fi card (Linux) |

The language applies as soon as you **Save**: open tablet pages reload in the new language. The
port and the console choice take effect at the next launch; a new console address is used right
away. Everything is saved in `oldstar.json`, in OldStar's settings folder (its path is shown at
the bottom of the window).

DM3: on the console, **SETUP > NETWORK**, choose **For Mixer Control** and a fixed IP address.
Its 2 stereo inputs are not shown. EQ, HPF and meters have not been tried on a real DM3 yet.

## On the tablet

### Top strip

The **Console** (hidden when the console is **None**), **Mics** (when receivers are set up),
**Apps**, **Windows**, **Companion** (when ticked in the Settings) and **Help** tabs, then the
link status:

| Light | Meaning |
|---|---|
| **Online** (green) | Real-time link |
| **Online (slow)** (green) | The network or browser blocks real time: slower link that works everywhere |
| **Connecting…** (yellow) | Looking for the PC |
| **Offline** (red) | PC unreachable; the page reconnects by itself and resumes where it was |

On a very small screen, the status is reduced to its coloured dot.

The **Companion** tab shows the Bitfocus Companion web emulator: the tablet becomes a Companion
pad. It stays loaded when you switch tabs. **Reload** restarts it; **Open separately** opens it in
another browser tab (useful if the page stays blank).

### Console

- One strip per input channel, or per mix (**Inputs / Mix** buttons): name, meter, fader, dB
  value and **ON** button. Strips scroll left and right.
- Move the fader by sliding a finger from anywhere on the strip: touching it does not make the
  level jump. Its travel follows a console fader (−∞ at the bottom, 0 dB at three quarters,
  +10 dB at the top).
- **EQ / Sends** opens a channel's details: EQ curve, band points to drag (frequency and gain),
  **GAIN**, **FREQ** and **Q** encoders turned by sliding a finger up or down, LOW and HIGH band
  types, **HPF**, **EQ ON** and **FLAT**. Below, the sends to each mix with their ON button.
- **SENDS ON FADER**: pick a mix (a bus on the M32); faders and ON buttons then set each
  channel's send to that mix. A yellow banner shows the mode; **Back to faders** returns to the
  main faders.
- Changes made on the console or on another tablet show up at once. Meters only run while the
  Console tab is shown, to spare Wi-Fi and battery.

### Mics

One card per wireless mic, updated several times a second:

- channel name, frequency, receiver brand and model;
- **battery** (five bars, plus remaining time on Shure or percentage on Sennheiser);
- **RF** of antennas A and B (active antenna in bold; in dBm on Shure);
- **audio** level (green bar, red near clipping, yellow line for the peak);
- **MUTE** when the receiver output is muted;
- alerts in red: low battery, low RF, audio peak, interference, transmitter muted, encryption
  error. A serious alert (battery, RF, interference, encryption) or an offline receiver turns
  the card red; a channel with no transmitter on is greyed out.

Supported receivers: **Sennheiser** EM 300/500 G3 and EM 2000/2050 (rear network port,
firmware 1.7.0 or later; the EM 100 G3 has no network and cannot be monitored), and **Shure**
Axient Digital AD4D and AD4Q. Add them in **Settings → Wireless mics** with their IP address;
they must be on the same network as the PC. The Shure receiver sees OldStar as a control
system (AMX, Crestron): normally nothing to set on it.

### Apps

The CueStar and JingleStar buttons (GO, Stop, Pause, previous or next cue, Black…), in large
size. The green light shows the app is answering. For CueStar: the standby cue, the media on
screen and the remaining time. For JingleStar: the standby cue, its remaining time and the
track; the cue buttons act on the project's first Cuelist, the playlist button on the first
playlist. In JingleStar, first enable OSC control (**Remotes → OSC**, port 8000); if OldStar runs
on another PC, put the JingleStar PC's IP address in `oldstar.json`.

### Windows

- Pick a **shortcut** (Lake Controller, CL/QL editor, zoomed areas) or any open PC window
  (**Refresh** updates the list). A window minimised to the taskbar cannot be shown: it is
  flagged.
- Touching the image clicks in the window: short tap = click, two quick taps = double-click,
  long press = right-click, slide = drag and drop. Slide with **two fingers** to scroll (mouse
  wheel on a PC).
- **Click: foreground** (real mouse clicks, the window comes to the front) or **Click:
  background** (the window gets the click without coming to the front). Some apps ignore
  background clicks: switch to foreground.
- **Actual size / Fit**: image at its size, or fitted to the screen. **Full screen** hides
  everything but the image; **✕** in the corner leaves it.
- **◀ Close**, always at the top, goes back to the list (Esc key on a PC).

Window capture works on Windows and macOS (not on Linux). On a Mac, OldStar needs two
permissions, in **System Settings › Privacy & Security**: **Screen Recording** to see windows
(then restart OldStar), and **Accessibility** for touches to click. macOS asks on first use.

### Help

This help, readable on the tablet.

## Trying without a console

- `oldstar --simulateur` starts a fake Yamaha QL1 on the PC and connects to it (faders moving by
  themselves, fake meters).
- `oldstar --simulateur-m32` does the same with a fake M32.
- `oldstar --simulateur-micros` adds a fake Sennheiser receiver and a fake two-channel Shure
  AD4D to try the Mics tab (they are only saved if you save the Settings during the test).
- `oldstar --console aucune` starts without a console, `oldstar --lang en` (or `fr`) chooses the
  language for this launch.
- `oldstar --sans-fenetre` runs without a window; the log is shown in the console.

## Troubleshooting

| Symptom | Check |
|---|---|
| The tablet cannot open the page | Same network as the PC? Right adapter in **Connection**? OldStar allowed through the firewall? |
| **Offline** on the tablet | Is OldStar still running? Is the tablet's Wi-Fi asleep? |
| Console **offline** | IP address and port in **Settings**; is the console on the same network? |
| No Mics tab | No receiver ticked in **Settings → Wireless mics** |
| Receiver offline | Right IP address? Same network? On Sennheiser, network enabled in the menu and firmware 1.7.0 or later |
| Hotspot refused (Windows) | No connection to share: plug in Ethernet or connect the Wi-Fi to a network. Is Wi-Fi off? |
| No Console tab | The console is set to **None** in **Settings** |
| A window stays black | It is minimised to the taskbar (or the Dock): restore it on the PC. On a Mac: Screen Recording permission |
| Touches do nothing | Try **Click: foreground**. On a Mac: Accessibility permission |

The **Log** nearly always tells what is going on.
