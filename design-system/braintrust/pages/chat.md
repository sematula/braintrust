# Chat page override

Dark-first chat surface inspired by ChatGPT and Grok. Master tokens stay the source for spacing, type, and accessibility; this page remaps color for a cinematic dark UI.

## Color

| Role | Hex |
| --- | --- |
| Background | `#0B0F14` |
| Surface | `#121821` |
| Elevated | `#1A2330` |
| Foreground | `#E8EEF5` |
| Muted | `#93A0B3` |
| Primary | `#5EEAD4` |
| Accent | `#F97316` |
| Border | `#243041` |
| Danger | `#F87171` |

Body text contrast on background is above 4.5:1. Primary buttons use dark text on teal.

## Layout

- Desktop: 280px conversation sidebar + centered thread max 760px.
- Mobile: sidebar becomes a drawer; composer stays pinned above the safe area.
- Touch targets at least 44×44px.
- Visible focus rings on every control.

## Motion

Subtle 160–220ms opacity/color transitions. Honor `prefers-reduced-motion`.
