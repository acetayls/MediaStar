# CueStar help

CueStar sends videos, images and sounds to an output screen (projector, stage screen, video
desk). The control screen, where you work, and the **output**, which shows the picture, run as
two separate programs: a busy control screen never delays a frame.

Three modules share the screen: the **Cuelist** (a running order of media fired with GO, which
can chain on their own), the **Slideshow** (Diaporama, a folder of photos and videos) and the
**Presentation** (Présentation, a PDF). The **Text** panel sits alongside to keep the written running order in view.

## Getting started

1. At startup the output opens full screen on the second display (in a window if there is only
   one). The bottom bar reads **Sortie : 1920×1080 @ 60.00 Hz** once it is ready.
   At the top right, the **Sortie** (output) pill is green while the output runs (with its
   screen's name) and red otherwise. Its **Plein écran** (full screen) button puts the output
   full screen or in a window (leaving full screen asks for confirmation).
2. In the **Cuelist**, click **Ajouter des médias** (Add media) or drop files on the list.
3. Double-click a cue, or click it to put it on standby and press **Space** (GO).
4. The red **NOIR** button puts black over the picture (playback goes on underneath); a
   second click brings the picture back. **Esc** stops playback: output to black.
5. Right-click a cue → **Réglages…** (settings) to set its rotation, in and out points, fades
   to black, volume and equalizer.

At startup, CueStar offers to **open the last project**, create a **new project** or **open a
project…** (Enter = first choice). If the last session was not saved, **Resume unsaved changes**
brings it back as you left it. **Enregistrer** (Save) writes the project to a `.cuestar` file;
when closing, CueStar offers to save the project if it changed.

Formats: videos (MP4, MOV, MKV, AVI, WebM, MXF, MPEG, TS, WMV…), images (JPEG, PNG, BMP, GIF,
TIFF, WebP) and sounds (MP3, WAV, FLAC, AAC/M4A, OGG). Decoding goes through libmpv.

## The screen

### Top bar

| Item | Role |
|---|---|
| Project name | Menu: New, Open, Save as, Rename |
| **Enregistrer** | Saves the project (**Ctrl+S**) |
| **Cuelist**, **Diaporama**, **Présentation** | Switches module; a hidden module keeps playing |
| **? Help** | Opens this help (**F1**) |
| **Préférences** | Tabbed window: output screen and engine, audio, test patterns, 4-corner mapping |
| **Monitoring** | Floating window showing the picture sent to the output; **Mapping actif** shows it warped as on the screen (CURRENT always stays straight) |
| **Télécommandes** | OSC, MIDI, Yamaha and Midas consoles, mappings, shortcuts |
| **🔒 SHOW** | Show mode: editing is locked during the show, see [Show mode](#show-mode) |
| **NOIR** | Black over the picture, playback goes on underneath; click again to bring the picture back (the button blinks while black is on). **Esc** stops playback |

### Bottom bar

- **Sortie** (output): green when the picture goes through libmpv, orange when libmpv is
  missing (the output then shows a test pattern), red when the output stopped (**Relancer la
  sortie** restarts it).
- mpv version and current decoder (GPU or CPU).
- **Dropped / delayed frames**: frames the output could not show on time, added up over every
  media since the last reset. Hover for details. To start again from zero: the **↺** button, a
  right-click on the counter → **Reset**, the OSC address `output/drops/reset` or a remote.
- **Média**: frame rate of the file on screen (the Output FPS setting does not change it).
  **Sortie**: refresh rate of the output screen; "demandé 25" when the screen runs at another
  rate than the one chosen (a multiple such as 50 Hz, or a refused change: hover for details).
- CPU and GPU load.

What the bottom bar shows depends on the levels ticked in the **Log** tab of the Preferences:
without Info or Debug (the default), the output state, messages and alerts (dropped frames as
soon as there are some). **Info** adds dropped / delayed frames, frame rates and CPU / GPU
load; **Debug** adds decoding, the mpv version and the GO → picture delay. The log always
records (Debug level) each dropped or delayed frame, with the media and where it was.

## The Cuelist

A running order of cues: each one is a media (video, image, sound), or **black**. The
**standby** cue plays on GO. It replaces the former Player (Lecteur): a project that had a
playlist in the Player finds it at the end of the running order, as chained cues with its
transition.

- **Ajouter des médias** (add media): files, a folder, **Un cue Noir** (a black cue, cut
  with the cue's transition) or **Un cue Texte** (a text cue, see [The Text cue](#the-text-cue)).
  You can also drop files and folders on the list.
- **GO** (or **Space**) plays the standby cue and puts the next one on standby. If the current
  cue is paused, GO resumes it.
- **GO BACK** (under GO, or **Backspace**) undoes a GO fired too early: what the Cuelist plays
  stops with a short fade to black (0.5 s) and the cue the last GO started goes back on standby.
  The next GO plays it again as if nothing had happened. One GO BACK per GO; it does not cut a
  slideshow or presentation started from its own tab. Allowed in Show mode.
- **⏮ / ⏭** (or **Up / Down arrow**) change the standby cue without playing it.
- **Pause** (or **P**) pauses and resumes the playing cue. **■ Arrêter** stops the Cuelist and
  cuts the picture if the Cuelist is on air (a slideshow or presentation started from its own tab
  keeps going).
- Click a cue: puts it on standby. Double-click: plays it. Drag a cue to reorder.

### The media on air

The top box shows the cue on air: its name, its **duration**, the elapsed time, a playback bar
(click or drag to move in the media) and the time left. It turns amber when paused and reads
**FIN DU MÉDIA** when a cue that stops at its end keeps its last frame: GO then plays the
standby cue.

### Chaining, looping

- The orange arrow at the start of a row: at the end of this cue, the next one **plays on its
  own**. The grey bar: at the end, we wait for GO, with the last frame on screen or black
  depending on the cue's **À la fin** setting (**Garder la dernière image** / **Passer au noir**).
- The loop icon at the end of a row **loops** the cue. Unticking it while the cue plays lets the
  current pass run to its end; then the cue chains to the next one or stops on its last frame,
  depending on its arrow.
- **Boucler la conduite** (loop the running order): after the last cue, the first one plays
  again (or waits for GO).
- **Standby cue transition**: picked from the menu (see [Transitions](#transitions)), with its
  duration in seconds. Each cue keeps its own; **À tous** gives it to the whole running order.

### Incomplete cues

A cue that will not play as planned is **flagged in red in the cue list**, with a warning
triangle before its name: its **media is missing** (file moved, deleted or drive unplugged; for
a Text cue, its background image), or the **output screen** or **audio output** chosen in the
Preferences is missing. Hover over the line to see what is missing. Slideshow media are
flagged the same way, in the list and in the thumbnails. Files are checked every 2
seconds: plugging the drive back in or putting the file back clears the flag by itself.

### Transitions

The same menu is used in the Cuelist, the Diaporama and the Présentation. The duration is set
in seconds; depending on the type, you also pick the direction of movement or the colour.

| Transition | Effect |
|---|---|
| **Coupe** (cut) | Straight to the next media |
| **Fondu enchaîné** (crossfade) | The next media appears while the previous one fades away |
| **Fondu au noir** (fade to black) | Fade to black, then fade up: the next media starts in black |
| **Fondu par une couleur** (dip to colour) | The picture goes through a colour (white by default), then the next one comes out of it |
| **Pousser** (push) | The next media pushes the previous one off screen (left, right, up, down) |
| **Couvrir** (cover) | The next media slides over the previous one |
| **Découvrir** (uncover) | The previous media slides off screen and uncovers the next one |
| **Volet** (wipe) | A soft edge sweeps across the screen, in the chosen direction |
| **Iris** | A circle opens from the centre |
| **Zoom** | The previous media moves forward as it fades, the next one arrives behind it |

Transitions that mix two pictures (all but cut and fade to black) need the normal output
display; with the fallback display (a single player) they go through black. The sound follows
as a crossfade.

### Preview: CURRENT and NEXT

The right-hand column shows **CURRENT** at the top (red frame): the picture actually going to the
output, with the media name and its time left. It stays visible in the Cuelist, the Diaporama and
the Présentation. In the Présentation, **NEXT** shows the slide "next" will display. In the
Diaporama, **NEXT** (green frame) shows the next media, with the bar of
time left in between (see [The Slideshow](#the-slideshow)). In the Cuelist, **NEXT** (green frame) shows below it the cue the next GO will
play, rotated as on the output. You can
move around in it without touching the output: click or drag on the bar under the picture,
**▶** plays the preview (silently), **⏮ / ⏭** step one frame back or forward (quick presses
are not lost). The time shows to the frame, as timecode (hours:minutes:seconds:frame). Once on the right frame,
**[ In here** or **Out here ]** sets the cue's in or out point there. The in and out marks are
drawn on the bar. **Aperçu** (above the running order) or its cross hides it, the « APERÇU » tab
on the right brings it back from any module; drag its left edge to set its width. The **Texte**
panel sits to its right, at the window edge.

Under the preview, **REMARQUES** (notes): a free comment for the standby cue (cue, instruction,
setting…), never on air. It also shows in grey after the cue's name in the running order, in
full on hover, and can be edited in the cue's settings.

The **transition** set under GO is the **entry** transition of the standby cue: it plays when
that cue starts. After GO, these buttons therefore set the next cue. A cue with its own fade in
(in its settings) always starts from black, whatever the transition; this is shown next to it.

### Right-click on a cue

| Command | Effect |
|---|---|
| **Lancer maintenant** | Plays the cue |
| **Réglages…** | Opens the cue settings (see [Editing an item](#editing-an-item)) |
| **File information…** | File details, like MediaInfo (see [File information](#file-information)) |
| **Renommer…** | Renames the cue (Enter to confirm) |
| **Retirer de la conduite** | Removes the cue (asks for confirmation for the cue being played) |

A cue with settings (rotation, points, fades, sound) carries the **✎** mark.

## Editing an item

Right-click a cue → **Réglages…**. At the top: its name, its **notes**, its media, its **entry
transition** and what happens **at the end** (wait for GO, or go on to the next cue). The rest follows JingleStar's
jingle editor. Settings are saved with the project.

- **Rotation**: 0°, 90°, 180° or 270° clockwise, for this file only (a portrait video, a screen
  on its side). The preview rotates too.
- **Volume** of the item's sound, in dB, and play **once** or **looped**.
- **Fades to black**: length of the fade in (from black) and of the fade out (to black), in
  seconds, picture and sound together.
- **Strip**: thumbnails of the media over its whole length, each placed at the moment it
  shows, drawn only once. Zoomed in, as in an editing application, the strip is cut into cells
  aligned on the film's frames, each with its exact picture (they arrive just after you stop
  zooming or moving); very close, one cell per frame. Drag the **in** and **out** handles
  to trim the start and the end; fades show as a veil on the strip. While dragging, the preview
  shows the exact picture at that point.
- **Preview**: the same navigation as the standby preview, with **[ In here** and **Out here ]**,
  to set a point to the frame. With the keyboard (outside text fields): **← / →** frame by
  frame, **Shift + ← / →** one second, **K** play / pause, **I** sets the in point and **O** the
  out point on the frame shown. Strip, preview and points sit in the **In and out points**
  panel, closed at first; the shortcuts work with the panel folded.
- **Points**: in, out and loop as timecode HH:MM:SS:FF (frame matched to the file's
  frame rate); fades stay in seconds. You can also type MM:SS or seconds, then Enter.
- **Equalizer**: low cut (12 or 24 dB/oct), low shelf, two bell bands, high shelf, as in
  JingleStar; the low and high bands can be shelf or bell (**Type** row). The sound's waveform shows behind the curve.
- If the cue is on air, volume, equalizer, fades, loop and rotation change at once, without
  cutting the picture.

### Still images

For an image, the editor offers the **display time**: **Until the next media** (the image stays
until the next GO) or **For** a number of seconds, after which the cue is over (and chains if
set to). A fade out
on an image needs a display time.

### The Text cue

**Add media → A Text cue** adds formatted text (a title, a speaker's name…) and opens its
settings. In the running order it is marked **Aa**.

- **Text**: one or more lines (Enter starts a new line). The cue's name follows the first line
  until you change it.
- **Font** (those installed on the computer), **G** bold, **I** italic.
- **Size** as a % of the screen height: the same setting looks the same in 720p, 1080p or 4K.
  Text too long for the space is shrunk until it fits.
- **Colour**, **Outline** (thickness and colour), **Shadow**.
- **Alignment**: left, centre or right, and top, middle or bottom of the screen; **Margin**
  around the text and **Line spacing**.
- **Background**: a colour (black by default) and, if you like, a **Background image…**, enlarged
  to cover the screen.
- **Preview**: a small render that follows the settings.

CueStar draws the text as an image at the output screen's resolution: the cue starts like a
photo, with its transition, display time, fades and what comes next. If the cue is on air, the
edited text replaces it straight away, without a transition. The text is saved with the project;
the background image is a media file like any other (**Relocate…** finds it).

## File information

Right-click a cue → **File information…**. The window details the container
and every video, audio and subtitle track: codec, profile, bit rate, resolution, frame rate,
scan type, colour space and range, channels, sample rate, language, metadata.

- **Search** filters the rows (for example "bit rate" or "HDR").
- **Show everything** switches to MediaInfo's complete view: every field, in every form.
- **Copy** puts the report on the clipboard as text, to send to a technician.

The report comes from the MediaInfo library when it is installed (`MediaInfo.dll` in CueStar's
`mpv` folder on Windows). Without it, CueStar shows what libmpv knows about the file. The file
is read in a separate program: a damaged file cannot crash the control screen.

## The Slideshow

Plays a folder of photos and videos.

- **Dossier** (folder): the folder to play; **Relire** picks up added or removed files.
- **Include subfolders**, **photo duration** (or **Passage manuel**, manual advance: each photo
  stays until "next"), **fit** (whole picture with black bars, fill the
  screen by cropping, automatic, or **Personnalisé…**: size, position and crop shared by all
  media) and **videos with sound** (played in full).
- **Transition**: how a photo makes way for the next media, picked from the menu (see
  [Transitions](#transitions)), up to half the photo duration. After a video, the change stays
  a cut. A project from before (« Fondu entre photos ») keeps its crossfade.
- **Liste / Vignettes** (above the media): the file list, or their thumbnails. Double-click a
  media to jump to it (unless shuffled).
- **Space** plays or pauses, **← / →** go to the previous / next media.
- **Right-click** a media → **Masquer la diapositive** (hide): it stays in the list (struck
  through, "masqué") but is not played; **Réafficher la diapositive** brings it back. Takes
  effect at once, even while playing. The same menu sets the media's **Cadrage** (framing:
  whole picture, fill, automatic, or as the slideshow) and **Taille, position, rognage…** (size,
  position, crop): a window to enlarge or shrink the picture (25 to 400 %), shift it and crop
  its edges (at most 45 % per side). It applies at once if the media is on screen.
- **Aléatoire** reshuffles on every round, **Tout boucler** starts over.
- **Preview** (right-hand column): **CURRENT** (red) what is on screen, **NEXT** (green) the
  next media ("Fin du diaporama" on the last one, without loop), and in between a bar of the
  time before the next one. Video: its time left. **Passage manuel**: no countdown, the bar is
  hatched ("MANUEL : en attente de « suivant »"). When paused, the bar stops.

Changes apply at once, without restarting the slideshow.

## The Presentation

Shows a **PDF** on the output, one page per slide: CueStar draws each page itself at the output
resolution. A PowerPoint presentation can be exported to PDF (in PowerPoint: File > Export >
PDF); PowerPoint files are no longer read directly.

- **Choisir…** (choose) or drop a PDF; **Relire** reloads the file after a change. The PDF
  and the selected slide are saved with the project and come back when it is opened.
- The **thumbnails** show every slide: click to select, double-click to show it on the output.
  **Taille** (size: slider, **+ / −**, or **Ctrl + wheel** over the list) makes them bigger to
  read them better.
- **LANCER** (go) shows the selected slide, then **SUIVANTE** (next, **Space** or **→**) and
  **←** move from slide to slide; **Aller à** (go to) jumps to a number. The next slide is
  prepared in advance.
- **Transition**: how one page makes way for the next, picked from the menu (see
  [Transitions](#transitions)). It is saved with the project.
- **Image noire à la fin** (black at the end): after the last slide, **SUIVANTE** goes to black
  (with the transition) instead of staying on the last page; **←** goes back to it.
- **Ajustement** (fit): whole picture, fill, auto, or **Personnalisé…** (custom: shared size,
  position, crop), as in the slideshow. **Right-click** a thumbnail: the slide's own framing
  (fit, **Taille, position, rognage…**). Applied at once to the slide on screen and saved with
  the project.
- **Esc** goes to black; **LANCER** shows the slide again.
- **B** or **period**: black screen, then back to the slide. **F5** starts from the first slide,
  **Shift+F5** from the selected slide; **Home** and **End** go to the first and last.

**Presentation remote** (PowerPoint-style clicker): works as is, no setup. **Page Down / Up**, the
black-screen button and F5 work in every tab as soon as a presentation is on screen, and also when
the output window has focus.

## The Text panel

The written running order, at the far right of the window (after the preview). Its cross closes it; the « ◀ TEXTE » tab on the right edge brings it back: bold, italic, underline, strikethrough,
colours, size. **Importer…** brings in an existing text. Each tab (Cuelist, Diaporama,
Présentation) has its own text: the panel shows the one of the tab on screen (its name is next
to « TEXTE »). All three are saved with the project.

## Video and sound output

**Préférences** opens the output settings, in tabs (Écran et moteur, Audio, Mires de test,
Mapping 4 coins):

- **Output screen**: automatic (first secondary screen) or a given screen. Full screen is set
  with the **Plein écran** button in the top bar.
- **Output FPS**: the output screen switches to this refresh rate when the output opens
  (Windows, macOS, Linux X11), after **Appliquer** (the output restarts, and what was playing
  comes back on screen). The list only shows the rates the chosen screen offers (when known). In the Cuelist, a video whose frame rate does not fit the
  screen shows its fps in orange. Under **Wayland** (KDE, GNOME…), the system does not let an
  application do this: set the rate in the system's display settings, or open an X11 session.
  The Preferences say so in place of the choice.
- **Garder cette fréquence en fermant la sortie** (keep this rate when closing the output,
  unchecked by default): the screen stays on the output FPS when the output closes, without the
  black resync (2 to 4 s depending on the screen).
- **Avancé** (advanced, collapsible): decoding, rendering, picture sync and interpolation.
  **Par défaut** puts them back to the recommended values.
- **Decoding**: automatic, GPU or CPU. **Fallback renderer** and **light rendering** for a small
  machine.
- **Picture sync**: **Mélange d'images** (frame blending, recommended and chosen by default)
  works like Automatic, and when the video frame rate does not fit the screen's (24 fps on
  60 Hz) it blends the two neighbouring frames instead of repeating one: motion stays even. It
  does nothing when the rates match, nor on test patterns (so as not to skew the measurement).
  The other choices: **Automatic, no blending**, **On the sound**, **On the screen (speed
  adjusted)**. **Interpolation** forces blending in every case.
- **Audio output**: sound card, HDMI of the output screen, Dante interface… and its volume.
- **Test patterns**: SMPTE bars, moving pattern, sync 25, 50 and 60 fps (a dial with one mark per
  frame, a hand that turns once per second, a red flash and a 1 kHz beep at −12 dBFS on the first
  frame of every second, timecode and frame counter), stereo (a French voice announces left,
  right, then both sides, then music plays on that side; the speaker concerned lights up on
  screen), grid, white, grey.
- **4-corner mapping**: move the picture's corners to fit a surface; arrows = 1 pixel,
  Shift + arrows = 10 pixels on the chosen handle. While the tab is open, the output shows the
  numbered handles, the picture outline and, as an option, a grid that follows the warp; all of
  it goes away when you leave the tab. **Points intermédiaires** adds a point in the middle of
  each edge and in the centre (3 × 3 grid) to bend the picture, like Resolume's or MadMapper's
  mesh warp; moving a corner takes its points along. **Bord adouci** (soft edge) feathers the
  outline over a few pixels (3 by default): no more jaggies on slanted edges. The picture can
  never flip or cross over: a move that would fold it is refused. Pixel positions, to the right
  of the grid, are typed then applied with **Appliquer** (or Enter); **Réinitialiser…** asks
  for confirmation.

Changes that need the output to restart say so: the screen goes black for a moment.

### NDI output

The **NDI** tab of the Preferences also sends the output picture over the local network, as
**NDI**: a video switcher, OBS, vMix, a monitor or another computer receives it as a source,
with no video cable. Everything applies live, without restarting the output.

- **Send the output picture over NDI**: the source shows up on the network as
  “MACHINE (CueStar)”.
- **Source name**: change it if there are several CueStars on the network.
- **Picture size**: **Same as the output** (the output screen resolution) or **Custom**, in
  pixels (width × height, or a common size from the list). The output picture is scaled into it
  without distortion: if the proportions differ, black bars fill the rest.
- **Frame rate**: **Same as the output** (one NDI frame per displayed frame, 60 per second at
  most) or a chosen rate (23.976 to 60 fps). With a chosen rate, CueStar sends exactly that many
  frames per second, with the latest output picture (repeated if the screen is slower): pick the
  rate of the switcher or the recording (25 or 50 fps in Europe).
- **4-corner mapping**: checked, the NDI picture is warped like on the output screen (if another
  projector receives it); unchecked, it is sent straight, like CURRENT. The setup guides are
  never in it.
- **Status**: name seen by receivers, size and frame rate sent, number of receivers.

The NDI picture is sent without sound. It is only copied while a receiver is connected. The NDI
output does not work with the fallback display.

Install **NDI Tools** (free) from **ndi.video** (link in the NDI tab), then restart CueStar: the
NDI library does not ship with CueStar. Without it, CueStar works as before and the tab says
so.

NDI® is a registered trademark of Vizrt NDI AB.

## Show mode

During the show, **Show mode** locks everything a stray click could damage. The **🔒 SHOW**
button in the top bar enters it in one click; it turns red and a **red frame** surrounds the
window. To leave it, click again: the “Leave Show mode?” question needs a click on **Leave Show
mode** (Enter is not enough, Esc or **Stay in Show** cancels). Output and playback go on either way.

**What keeps working**: GO, pause, stop, next or previous cue, standby, **Play now**, Loop the
cuelist, Slideshow playback (previous, next, Shuffle, Loop all), Presentation navigation (Go to,
next, previous, clicker), **BLACK**, Esc, Monitoring, switching the output **to** full screen, the
**Text** panel and the **text of Text cues** (Settings… of the Text cue), Save (Ctrl+S), Help, and
all OSC, MIDI, console and Companion control.

**What is locked**: adding and removing cues, file drag and drop and reordering, renaming,
settings of media and Black cues, the standby cue's transition, Slideshow folder and settings,
hiding and framing media, Presentation file and settings, slide framing, project name, New,
Open, Save as, **Preferences**, **Remotes**, and taking the output out of full screen (button and
F key).

When quitting CueStar in Show mode, the “Quit CueStar?” question says so, and Enter does not
quit: click **Quit**.

**Resume the show after an unexpected shutdown** (Preferences → System, off by default): if
CueStar stops abruptly in Show mode (crash, power cut), the next launch skips the start screen,
reopens the last session in Show mode, reopens the output and puts the Cuelist back on its
standby cue. **Nothing restarts by itself**: the screen stays black until the next GO; a banner
says so. A normal exit, even in Show mode, does not resume.

## Projects and saving

- **At startup**: Open last project, New project or Open a project… The session (lists,
  settings, text) is also kept continuously: if it has unsaved changes, **Resume unsaved
  changes** brings it back.
- **When closing**: if the project changed, CueStar asks "Save changes?" (Save, Don't save,
  Cancel).
- **Ctrl+S** saves the project, **Ctrl+Shift+S** saves it elsewhere, **Ctrl+O** opens one,
  **Ctrl+N** starts a blank project (after confirmation).
- If media were moved, a banner says so: **Relocaliser…** looks for them by name in a folder.
- Machine preferences (output screen, decoding, sound, remotes) do not travel with the project.

## OSC control

CueStar can be driven remotely over OSC (QLab, TouchOSC, Chataigne, Companion, a script…), with
the same settings as JingleStar.

### Enable

OSC control is **on out of the box**, listening on the network, with OSCQuery and the mDNS
announcement: Companion (or another controller) finds CueStar and reads its state with no setup.
In **Télécommandes**, **OSC** tab, you can turn it off or change the options, then click
**Apply**:

| Setting | Default | Role |
|---|---|---|
| Access | Network | **Local**: from this PC only; **Network**: from other machines |
| Port (UDP) | 9000 | Port CueStar receives commands on |
| Prefix | `/cuestar` | Start of every address |
| OSCQuery | on, port 9001 | HTTP server describing the addresses and the current state |
| Discovery | on | mDNS / Bonjour announcement for automatic discovery |
| Advertised name | CueStar | Name shown on the network |

Once applied, the window shows the IP address and listening ports, or the error if a port is
taken, then the last message received.

### Addresses

Numbers start at 1. Addresses are given with the default prefix; the original Diaporama
addresses (`/diaporama/…`) are accepted too, and so are the former Player's
(`/cuestar/lecteur/…`), served by the Cuelist.

| Address | Argument | Effect |
|---|---|---|
| `/cuestar/show` | — or int (0, 1) | Show mode: no value toggles, 1 turns it on, 0 leaves it (no confirmation); the state is in the feedback (`show`) |
| `/cuestar/noir` | — or int (0, 1) | Black over the picture: no value toggles, 1 puts it on, 0 brings the picture back |
| `/cuestar/output/drops/reset` | — | Resets the dropped and delayed frame counter |
| `/cuestar/ndi/on` | — or bool | NDI output: with no value it toggles, 1 turns it on, 0 off (like the Preferences checkbox; refused, with a log message, if the NDI library is not found) |
| `/cuestar/cuelist/goto` | int | Plays cue number n at once |
| `/cuestar/cuelist/loop` | bool | Loop the running order |
| `/cuestar/cuelist/transition` | `cut`, `fade`, `black`, `dip`, `push`, `cover`, `uncover`, `wipe`, `iris` or `zoom`, then float (s) | Standby cue transition and duration |
| `/cuestar/cuelist/go` | — | Plays the standby cue (or resumes) |
| `/cuestar/cuelist/goback` | — | GO BACK: fades out what the last GO started and puts that cue back on standby |
| `/cuestar/cuelist/play`, `pause`, `toggle`, `stop` | — | Cuelist transport |
| `/cuestar/cuelist/next`, `prev` | — | Next / previous standby cue |
| `/cuestar/cuelist/standby` | int | Puts cue number n on standby |
| `/cuestar/cuelist/text` | int, then string | Replaces the text of Text cue number n (on screen at once if it is on air); ignored, with a log message, if it is not a Text cue |
| `/cuestar/diaporama/play`, `pause`, `toggle`, `stop` | — | Slideshow transport |
| `/cuestar/diaporama/next`, `prev` | — | Next / previous media |
| `/cuestar/diaporama/goto` | int | Media number n |
| `/cuestar/diaporama/hide` | int, then optional bool | Hides (1) or shows (0) media number n of the list, hidden media included, like the right-click; with no second value: toggles |
| `/cuestar/diaporama/settings/shuffle`, `loop`, `recursive`, `video_sound`, `manual` | bool | Slideshow settings (`manual`: manual advance) |
| `/cuestar/diaporama/settings/photo_duration` | float (1 to 60 s) | Photo duration |
| `/cuestar/diaporama/settings/fit` | `contain`, `cover` or `auto` | Fit |
| `/cuestar/diaporama/settings/transition` | same names as `cuelist/transition`, then float (s) | Transition between photos and duration |
| `/cuestar/diaporama/settings/folder` | string | Folder to play |
| `/cuestar/presentation/start`, `start_here` | — | Start the Presentation from the first page, or from the selected page |
| `/cuestar/presentation/next`, `prev`, `first`, `last` | — | Next, previous, first, last page |
| `/cuestar/presentation/goto` | int | Page number n |
| `/cuestar/presentation/black` | — | Black screen, or back to the page |
| `/cuestar/presentation/stop` | — | Stop the Presentation (black) |

- Triggers fire with no argument or a non-zero value: a button sending 1 on press and 0 on
  release fires only once.
- Booleans accept `T`/`F`, an int or a float (≥ 0.5 = true), or `true`/`false`/`on`/`off`.
- Bundles are accepted.

### State feedback

`/cuestar/subscribe` (argument: reply port, optional) subscribes the sender for 5 s: renew it
every 2 to 3 s. CueStar sends it `media`, `paused`, `time`, `remaining`, `lecteur/playing`,
`cuelist/standby`, `cuelist/standby_name`, `cuelist/paused` (the Cue list is paused),
`diaporama/index`, `diaporama/paused` (the Slideshow is paused), `diaporama/next_name` (NEXT
media name, empty if none), `diaporama/next_in` (seconds before the next media, -1 in manual
advance or when stopped), `presentation/index` (page on screen), `presentation/next_page` (page
that “next” will show, 0: end black or end), `ndi/on` (NDI output requested), `ndi/receivers`
(connected NDI receivers) and `owner` (module holding the output: `cuelist`, `diaporama`, `presentation`). `paused`
stays the output pause, whatever the module.

### OSCQuery

- `http://<ip>:9001/` returns the address tree as JSON (types, access, ranges and current
  values).
- `http://<ip>:9001/?HOST_INFO` returns the server information.
- `http://<ip>:9001/<path>?VALUE` returns one node's value.

Read-only nodes also give the media on screen, the position, the remaining time, the number of
items and cues, the playing item, the standby cue's name and notes (`cuelist/standby_comment`)
and the last cue started (`cuelist/running`).

### Example

```
oscsend localhost 9000 /cuestar/cuelist/goto i 3
oscsend localhost 9000 /cuestar/cuelist/go
oscsend localhost 9000 /cuestar/cuelist/transition sf black 1.5
curl http://localhost:9001/cuestar/cuelist/standby_name?VALUE
```

## MIDI and console control

**Télécommandes** links MIDI controllers, a Yamaha console or a Midas M32 / Behringer X32 to
CueStar's actions, as in JingleStar:

1. Connect the source in the **MIDI**, **Yamaha** or **Midas M32 / X32** tab.
2. In **Mappings**, add a row, pick the action, click **Learn**, then touch the note, the
   controller or the console key.

Available actions: GO, GO BACK, next cue, previous cue, pause, stop, play cue number (from the value
received) and loop the running order for the Cuelist; play, pause, stop, next, previous for the
Slideshow; **Black**; dropped frame counter reset. Saved mappings of the former Player act on
the Cuelist.

## Keyboard and mouse shortcuts

The key list is also in **Télécommandes → Shortcuts**. Single keys do nothing while you type
in a text field.

| Action | Shortcut |
|---|---|
| Black: cut the output | **Esc** |
| Output window (when it has the keyboard): leave full screen | **Esc** or **F** twice within 1.5 s |
| Open or close help | **F1** |
| Cuelist GO; Slideshow play / pause | **Space** |
| Cuelist GO BACK (undo the last GO) | **Backspace** |
| Cuelist pause / resume | **P** |
| Previous / next standby item or cue | **Up / Down arrow** |
| Slideshow previous / next media | **Left / Right arrow** |
| Save / Save as | **Ctrl+S** / **Ctrl+Shift+S** |
| Open a project | **Ctrl+O** |
| New project | **Ctrl+N** |
| Text: bold / italic / underline | **Ctrl+B** / **Ctrl+I** / **Ctrl+U** |
| Edit an item, file information | Right-click the item |
| Play an item or a cue | Double-click |
| Move around in the preview | Click or drag on the bar under the picture |
| Cue settings: previous / next frame | **Left / Right arrow** |
| Cue settings: one second back / forward | **Shift + Left / Right arrow** |
| Cue settings: play / pause the preview | **K** |
| Cue settings: in / out on the frame shown | **I** / **O** |
| Presentation: thumbnail size | **Ctrl + wheel** |
| Search the help | Ctrl+F in the help window |

## Troubleshooting

- **The output shows a test pattern instead of the media**: libmpv was not found. Put
  `libmpv-2.dll` next to CueStar or in its `mpv` folder, then restart.
- **Output stopped** (red light): **Relancer la sortie** in the bottom bar.
- **Dropped or delayed frames keep rising**: try **GPU** decoding, **light rendering** or
  **Match the screen refresh rate to the video** in **Préférences**; **File information**
  shows whether the media is very heavy (bit rate, resolution, 10-bit).
- **No sound**: pick the card in **Préférences → Audio**.
- **Media not found**: **Relocaliser…** in the banner.
- **Odd behaviour or a crash**: the `cuestar.log` journal, in the configuration folder, keeps
  errors and crash traces.
- **OSC does not respond**: check that control is enabled and applied, the access (Local or
  Network), the port, the address prefix, and that the firewall lets the UDP port through.
