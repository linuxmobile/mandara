# Color science

Mandara builds its palettes with the Material You colour engine (HCT, based on CAM16), then tweens between colours in OKLCH. This page explains where the colours come from and how they change. [The Material color system](color-system.md) is the full reference for roles, schemes and contrast levels. For making your other apps follow the same palette, see [App themes](app-themes.md).

## Palettes from your wallpaper

Material You schemes come in ten styles: Tonal Spot, Vibrant, Expressive, Fidelity, Fruit Salad, Monochrome, Neutral, Content, Rainbow and CMF. Mandara takes a seed colour from your wallpaper and re-ranks it before building the palette, so vivid colours lead. A grey sky does not flatten your whole desktop into grey. The scheme also comes at three contrast levels (Standard, Medium and High), which you can pick in Studio.

## Presets

Mandara presets take their cue from Alexandria: Mandara Corniche, Montaza Twilight, Mandara Obsidian, Qaitbay Citadel, Pharos Night, and Stanley Sunset. Community favourites ship alongside them: Catppuccin, Rosé Pine, Kanagawa, Tokyo Night, Nord, Gruvbox, Eldritch, and Vesper.

## Changing colour

Theme changes crossfade in OKLCH. Interpolating in a perceptual colour space keeps the middle of a blend clean instead of passing through muddy greys. Light and dark mode can switch manually, follow the system, or run on a daily schedule.

Cross-app theming works differently. It is opt-in per app, and every app starts off. [App themes](app-themes.md) covers which apps can follow your palette, what switching one on writes, and how switching it off restores your files.

## Accessibility and style

High-contrast mode puts WCAG AAA text on every surface. Corner roundness, shadows, panel edges, backdrop dim, text weight, and a global animation-speed multiplier sit in the same part of Studio, because they change how the palette reads as much as the palette itself.
