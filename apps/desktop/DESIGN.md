---
name: Fanfiction Archive
description: Dark, quiet, number-first desktop and phone UI for one person's fanfiction library
colors:
  ink: "#0f1110"
  surface: "#171a18"
  field: "#222624"
  line: "#262a27"
  field-edge: "#3d443f"
  axis: "#333833"
  text: "#ecebe6"
  muted: "#a9aca5"
  faint: "#8f928b"
  moss: "#a9bd5f"
  moss-light: "#cbdb93"
  moss-deep: "#262b17"
  moss-edge: "#525e30"
  warn: "#e06c75"
  warn-light: "#f0959c"
  panel-warn: "#1f1617"
  row-warn: "#2a1d1f"
  edge-warn: "#4a2a2e"
  muted-warn: "#b89c9f"
typography:
  display:
    fontFamily: "Inter, system-ui, sans-serif"
    fontSize: "3rem"
    fontWeight: 600
    lineHeight: 1
    letterSpacing: "-0.025em"
  figure:
    fontFamily: "Inter, system-ui, sans-serif"
    fontSize: "1.875rem"
    fontWeight: 700
    letterSpacing: "-0.025em"
    fontFeature: "tnum"
  title:
    fontFamily: "Inter, system-ui, sans-serif"
    fontSize: "1.25rem"
    fontWeight: 600
    letterSpacing: "-0.025em"
  body:
    fontFamily: "Inter, system-ui, sans-serif"
    fontSize: "1rem"
    fontWeight: 400
  label:
    fontFamily: "Inter, system-ui, sans-serif"
    fontSize: "0.875rem"
    fontWeight: 400
rounded:
  sm: "4px"
  lg: "8px"
  2xl: "16px"
  full: "9999px"
spacing:
  card: "20px"
  stack-phone: "20px"
  stack-desktop: "24px"
  gutter-phone: "24px"
  gutter-desktop: "40px"
components:
  button-primary:
    backgroundColor: "{colors.moss}"
    textColor: "{colors.ink}"
    rounded: "{rounded.lg}"
    padding: "0 16px"
    height: "44px"
  button-secondary:
    textColor: "{colors.text}"
    rounded: "{rounded.lg}"
    padding: "0 16px"
    height: "44px"
  button-danger:
    backgroundColor: "{colors.warn}"
    textColor: "{colors.ink}"
    rounded: "{rounded.lg}"
    padding: "0 16px"
    height: "44px"
  input:
    backgroundColor: "{colors.field}"
    textColor: "{colors.text}"
    rounded: "{rounded.lg}"
    padding: "0 12px"
    height: "44px"
  card:
    backgroundColor: "{colors.surface}"
    rounded: "{rounded.2xl}"
    padding: "20px"
---

# Design System: Fanfiction Archive

The look of the Atlas apps, taken from Atlas Finances. The code is the source:
colours are in `tailwind.config.js`, control styles in `src/components/ui.ts`. When one of those changes, change this file
too. `src/styleScale.test.ts` fails the build on hand-typed sizes, radii and hex colours.

The one change of accent: moss (#a9bd5f) replaces herb. Its light, deep and edge variants are moss light, moss deep and
moss edge.

## Overview

A dark, quiet tool for someone who opens it to read a title, pick a fic and leave. Near-black green-grey surfaces, one
typeface, one green, one red. Covers are the loudest thing on the screen. There is no light theme.

It is used on a phone as much as on a desktop, so both are designed, not one shrunk from the other.

## Colors

### Primary
- **Moss** (#a9bd5f): the main action, the current choice, the reading status that is active. Moss light is for links
  and active navigation. Moss deep with moss edge is the quiet filled version, for a pressed filter or a guessed answer.

### Neutral
- **Ink** is the page, **surface** a card, **field** the inside of an input.
- **Line** separates: card edges and dividers. **Field edge** outlines anything a person can press or type in.
- **Text**, **muted**, **faint**: the value, its label, and the fine print.

### Status
- **Warn** (#e06c75) fills destructive buttons and marks errors. **Warn light** (#f0959c) is red as text.

### Data
- **Cover colours are data.** Each fandom has a colour chosen by the person, and each cover is drawn from the library's
  own image. Their colours are set inline from the data, never as Tailwind classes, so they stay out of the palette.
  The style test checks classes only, so a fandom colour does not need a token.
- **Reading themes are content.** Any colour that belongs to a book (a theme, a cover, a passage highlight in the text
  itself) is the book's own. It is not a UI token and is not checked against the palette.

### Rules
**The One Red Rule.** Red means an error, a delete, or a fic that is removed. No orange, no second warning colour.

**The Red Text Rule.** Red words use warn light, never warn.

**The Edge Rule.** If it can be pressed, its outline is field edge. If it only holds things, its outline is line.

**The Words Rule.** A colour is never the only signal. A guess is marked with the word "Guess", a cut or a kept
passage has its word on the button, and a status has its name.

## Typography

Inter throughout, with tabular figures so columns of words line up. Inter is bundled with `@fontsource/inter`, never
loaded from the network.

- **Display** (600, 36px phone, 48px desktop): the screen title.
- **Figure** (700, 24px phone, 30px desktop): the one number a card is about.
- **Title** (600, 18px phone, 20px desktop): a card's heading.
- **Body** (400, 14px phone, 16px desktop). Text inputs stay 16px on phones so iOS does not zoom.
- **Label** (400, 14px) for card labels. 12px is for fine print only, and nothing is smaller.

## Layout

- One column on phones, with 24px gutters. The bottom bar is fixed under 1024px. Desktop has one top bar, 40px
  gutters, and content at most 1440px wide.
- Cards stack 20px apart on phones and 24px on desktop.
- Every screen works from 360px to 1920px with no horizontal scroll. Wide tables sit inside their card. On phones a
  table row becomes a two-line item.
- A long list fills the full width rather than one tall column beside an empty one.

## Elevation & Depth

Flat. Depth is the step from ink to surface to field, plus a one-pixel edge. No shadows, gradients or glass. A dimmed
backdrop is the only layer over a page.

## Shapes

8px for controls and small rows, 16px for cards and sheets, fully round for filters, 2:3 with 8px corners for covers.
4px for tiny badges.

## Components

- **Buttons:** 44px tall, 8px corners, medium weight. Primary is filled moss with ink text, one per view. Secondary is an
  outline. Danger is filled warn. Disabled is 40% opacity.
- **Inputs:** 44px tall, field background, field-edge outline that turns moss on focus.
- **Cards:** surface, line edge, 20px padding. A card holds one subject.
- **Filters:** round, field-edge outline, moss deep when on.
- **Sheets and dialogs:** a sheet slides up from the bottom on phones in 260ms, at most 75% of the screen, scrolling
  inside. A centred dialog on desktop. The page behind does not scroll. A sheet that loads its data opens at full height
  so it does not jump.
- **Covers:** 2:3, 8px corners, lazy loaded, with the title and author as the alt text.
- **Focus:** a 2px moss outline, offset 2px. Motion is off when the device asks for reduced motion.

## Do's and Don'ts

### Do:
- **Do** use Tailwind's built-in sizes and the shared button and input styles.
- **Do** keep anything tappable at least 44px tall. Chips in a group can be 36px.
- **Do** write short, plain labels, in sentence case.
- **Do** show dates as "Dec 28, 2026" and numbers with commas.
- **Do** keep the reader's place after an edit or a trip to a fic.

### Don't:
- **Don't** use orange, or a second accent colour.
- **Don't** put em dashes in interface text.
- **Don't** show a button for something that does not exist yet.
- **Don't** let a sheet or button change size or state just after it opens.
