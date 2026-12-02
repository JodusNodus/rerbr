# Screens: ultrawide, curved and triple

ReRBR can draw the stage at its true size for the screen in front of you. Tell the launcher how big the screen is and
how far your eyes are from it, and it works out the field of view that makes a corner 50 m ahead look 50 m ahead. The
settings are in the Screen section of Settings > Graphics & sound:

1. Pick Single or Triple, and for a single screen Flat or Curved.
2. Pick your screen under Common screens, or enter its size, aspect ratio and, for a curved one, its radius.
3. Enter your distance to it, in centimetres or inches. For Triple, also the bezels and the side angle.
4. Leave Field of view on "Match my screen".

The section shows what you get, for example "89° across, 27° high from your seat", and a small drawing of the
screen and your view seen from above. Aspect ratio stays on Auto unless the monitor's resolution doesn't match the
screen's shape: Auto reads it from the monitor.

Measure the distance sitting as you drive, from your eyes to the middle of the screen (the centre screen for Triple).
A tape measure from the bridge of your nose is close enough. Sit with the middle of the screen at eye level if you can:
the view assumes it, as iRacing's and Le Mans Ultimate's setups do.

Nobody has tried Curved on a real curved monitor yet, or Triple on a real triple rig. The geometry is tested in code
and in screenshots. If you have one of these setups, please [report](https://github.com/JodusNodus/rerbr/issues/new/choose)
how it looks.

## Field of view

The true field of view is the angle your screen covers from where you sit. At that setting the world on screen is
the size it would be through a window. A wider setting shows more but makes everything smaller and further away. A
narrower one zooms in.

Field of view in the Screen section has two settings:

- **Match my screen.** The in-car views use the true field of view, worked out again whenever you change the size,
  radius or distance. The Camera section's slider shows the value greyed out.
- **Manual.** The Camera section's slider sets it, 50° by default. The Screen section still shows your screen's true
  field of view next to it.

Picking Curved or Triple turns on Match my screen. Single starts on Manual, so nothing changes for a player who never
opens the section. Changing the field of view on the pause menu's Camera page while driving switches to Manual and
keeps the value you chose.

The chase view keeps its own slider, 65° by default, because a camera behind the car has no true size to match.

## Single screen

This covers any one flat monitor, ultrawides included. Choose Flat and Match my screen, then enter its diagonal and
your distance from it. The field of view covers the whole width.

A flat ultrawide is where this matters most. At 50° a 49" 32:9 panel at 70 cm looks zoomed in, because the panel
covers about 81° of your view. Some examples at 70 cm:

| Screen | True field of view |
| --- | --- |
| 27" 16:9 | 46° |
| 34" 21:9 (3440x1440) | 59° |
| 49" 32:9 | 81° |

## Curved screen

Choose Single, then Curved, and enter:

- the diagonal, in inches;
- the curve's radius in millimetres. Makers write it as a number and R, so 1800R is 1800 mm. The buttons pick the
  common ones;
- the distance from your eyes to the middle of the panel.

A flat image on a curved panel bends straight lines and stretches the edges. Curved corrects that: ReRBR draws the
whole panel as one view, then bends it to match your panel's curve, so seen from your seat the road's edges, poles
and the horizon stay straight and nothing stretches towards the edges. It is like looking through a curved window. A
screenshot of it looks slightly bowed on a flat screen; the panel's curve straightens it.

The correction is exact for the size, radius and distance you enter, with your eyes level with the panel's middle
and centred on it. Sitting a little off still looks close.

In this mode the field of view sliders and the Camera page set the angle of the whole panel, edge to edge. The true
field of view is wider than the same panel flat, because the curve brings the edges towards you:

| Screen at 70 cm | Flat | Curved |
| --- | --- | --- |
| 34" 21:9, 1800R | 59° | 62° |
| 49" 32:9, 1800R | 81° | 89° |
| 49" 32:9, 1000R | 81° | 94° |

The HUD, the menus and the loading screen sit in the middle of the panel, at most 16:9 wide.

From the command line the viewer takes `--curved DIAGONAL,RADIUS,DISTANCE`, for example `--curved 49,1800,70`, and
`--screen-aspect W:H` (for example `32:9`) when the panel's shape differs from the window's pixels.

## Triple screens

Choose Triple for three like flat monitors side by side, the outer ones turned towards you. Enter:

- each screen's diagonal and aspect ratio;
- the bezel, the frame around each screen's image in millimetres. Two bezels sit between neighbouring images, and
  the picture continues behind them as it would behind a window frame;
- the distance from your eyes to the centre screen;
- the side angle, how far the outer screens are turned in. Auto turns them to face your eyes.

Then pick how the screens are connected. "One wide display" is a single spanned desktop, such as NVIDIA Surround or AMD
Eyefinity: ReRBR splits one window into thirds. "Three monitors" opens a borderless fullscreen window on each monitor
you name, and needs fullscreen on.

In triple mode the field of view sliders set the centre screen's angle, and the side screens follow from the angle
and bezels. The HUD and menus go on the centre screen. From the command line: `--triple DIAGONAL,BEZEL,DISTANCE[,ANGLE]`
and `--triple-monitors LEFT,CENTRE,RIGHT`.

Triple screens are drawn flat; curved triples aren't supported. If a settings file turns on both Curved and Triple,
Triple wins.

## Limits

- Triple: some effects are worked out for each screen's view on its own, the glare around bright light and the
  local exposure that follows it. Where two views meet they can differ a little, 1 to 4 levels of 255 on average in
  test shots. The bezels hide it. The exposure follows the centre view.
- Triple: three views cost more than one, mostly on the CPU.
- Curved draws one view, so it has no seams and costs about what a single screen does. The view is drawn about a
  sixth wider and taller than the window (49" 32:9 1800R at 70 cm), so the middle keeps its full sharpness; that costs
  some extra GPU time.
- Replays exported as video stay a single view.
