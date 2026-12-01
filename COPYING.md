# MacPad++ — the terms it is distributed under

MacPad++ is licensed under the GNU General Public License, version 3, whose
full text is in [LICENSE](LICENSE) verbatim, unmodified. This file is the
project notice that used to sit on top of it, kept separate so that a machine
reading LICENSE finds the standard licence text and reports the licence as
GPL-3.0 rather than as something custom. The notice narrows nothing in the
GPL; it states the boundary of what the GPL covers here.

---

COPYING -- the terms under which MacPad++ is distributed.
The full GNU General Public License text is in the file LICENSE, unchanged.

MacPad++ is Copyright (C) 2026 Iulian Duminica.

MacPad++ is free software: you can redistribute it and/or modify it under the
terms of the GNU General Public License as published by the Free Software
Foundation, either version 3 of the License, or (at your option) any later
version. Every source file says the same thing as
"SPDX-License-Identifier: GPL-3.0-or-later".

MacPad++ is distributed in the hope that it will be useful, but WITHOUT ANY
WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A
PARTICULAR PURPOSE. See the GNU General Public License for more details.

You should have received a copy of the GNU General Public License along with
this program. If not, see <https://www.gnu.org/licenses/>.

******************************************************************

CLARIFICATIONS AND EXCEPTIONS

These are MacPad++'s own, written in plain words. They exist because MacPad++
loads plugins, and they are modelled on the clarifications Notepad++ publishes
for its code. They narrow nothing in the GPL below; they state the boundary of
what the GPL covers here.

1. A plugin is not a derived work of MacPad++ just because it loads into it.

   A plugin that talks to MacPad++ only through the published plugin interface
   (the message constants and structures in crates/plugins, and the Notepad++
   and Scintilla messages that a Notepad++ plugin already uses) may be licensed
   however its author chooses, including proprietarily. Distributing such a
   plugin does not require releasing its source.

   The exception covers the plugin and nothing else. It does not apply to a work
   that copies, modifies or links against MacPad++'s own code, and it does not
   apply to MacPad++ itself.

2. The vendored Scintilla and Lexilla sources keep their own licence.

   vendor/scintilla and vendor/lexilla are upstream's files, unmodified, under
   the permissive licence in their own License.txt (Copyright 1998-2021 Neil
   Hodgson). The GPL header above does not apply to them. See
   THIRD-PARTY-NOTICES.md for the full list.

3. Notepad++ is not the licensor of MacPad++'s code.

   MacPad++ shares no source file with Notepad++. It was written from
   Notepad++'s behaviour, key bindings and file formats. Notepad++ is a
   trademark of its authors, and this licence grants no right to use it.

If any clarification above cannot be applied, the GNU GPL text below governs by
itself, and the rest of this file is unaffected.
