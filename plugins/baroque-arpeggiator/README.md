# Baroque Arpeggiator

Route MIDI into the plugin and send its MIDI output to an instrument.
Each MIDI channel has its own held chord. Hold a chord to hear the bottom
note on the first step of each loop. Select **Presets > Ringing guitar**
to hear four chord positions build up and sustain together.

## Playback

- Key 1 is the lowest pitch. With **Wrap with octave** enabled, key 4 of
  a three-note chord plays key 1 an octave up. Disable it to rest instead.
- With **Host sync** off, the first held key starts the pattern. Changing
  the chord retargets sounding notes immediately. Release all keys to stop.
  Enable **Host sync** to follow the playing transport instead.
- **Steps** sets the loop length and **Keys** sets the number of active
  lanes. Reducing either hides the unused part of the pattern. Increase
  it again to bring the notes back. Clear and presets replace the entire
  pattern, including hidden notes. Undo restores them.
- **Sync** sets the step duration. **Triplet** fits three steps in the
  time of two. **Gate** shortens just the last step of each note.
  Sustained notes stop at the loop boundary.

## Editing

Double-click an empty cell to add a note. Hold the second click and drag
right to extend it. Drag an existing note by its right edge to resize it.
Double-click to remove it. **Fill** writes separate notes in every cell
of a rectangle. **Erase** removes the notes you drag across.

Drag empty space for a selection, Ctrl-click to toggle notes or Shift-click
to select a range. Drag selected notes to move them, or Ctrl-drag to copy.
The inspector sets key, octave and length for the selection. Notes written
over other notes on the same lane replace only the covered interval.

Click a step number to move the mint edit line to the start of that step
without changing the selection. **Split** (S) cuts selected notes that
cross the line. **Split on Grid** (Shift+S) turns every selected note into
one-step notes. All pieces stay selected and keep their octave. Undo
reverses the whole split. In compact windows both actions are under **Edit**.

Click empty space to set the mint insertion line. The amber line follows
playback. Paste keeps the original lanes and gaps and advances the
insertion line by the copied span. The whole phrase must fit in the loop.
Scroll with the wheel, or Shift-wheel for horizontal movement.

Use Ctrl+A, Ctrl+X/C/V, Delete, Escape and Ctrl+Z/Y while the editor has
keyboard focus. Arrow keys move the selection. Shift+Up/Down changes the
octave. Compact windows group clipboard actions and Clear under **Edit**.

Factory patterns use the first 16 steps and up to four keys. Loading one
keeps your current controls. The project stores the notes and controls.
The clipboard and undo history are local to the editor.
