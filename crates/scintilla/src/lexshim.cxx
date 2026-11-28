// A minimal standalone driver for Lexilla's lexers.
//
// Lexilla's lexers are built to run inside Scintilla: `Lex()` reads text from an
// `IDocument` and writes styles back into it. This file implements just enough of
// `IDocument` to answer those calls for a byte buffer held in memory, which turns
// all 142 lexers into a function from text to a style byte per character - with no
// editor window, no thread, and no Scintilla message machinery.
//
// Why not use syntect for everything: MacPad++ highlights with syntect, whose
// default set has 63 grammars. Notepad++ offers ~140 languages because it uses
// Lexilla, which is vendored and compiled into this crate already. Driving the
// lexers directly is what closes that gap without hand-porting grammars.
//
// The styles are mapped to colours by *semantic name* - `NameOfStyle()` returns
// "keyword", "comment", "number", "string" - not by number. Style numbers are
// per-lexer and mean nothing across languages; the names are the contract, and
// Lexilla documents them.

#include <cstring>
#include <string>
#include <vector>

#include "ILexer.h"
#include "Scintilla.h"
#include "SciLexer.h"
#include "Lexilla.h"

using namespace Scintilla;

namespace {

/// An IDocument over a byte buffer, with a style array the lexer writes into.
///
/// Every method is the obvious one for a buffer. The ones a lexer needs least -
/// decorations, indentation, DBCS - answer plainly; a lexer that asks for UTF-8
/// character widths gets UTF-8 decoding, because the buffer is UTF-8.
class BufferDoc final : public IDocument {
public:
	const char *text = nullptr;
	Sci_PositionU len = 0;
	std::vector<char> styles;
	std::vector<int> lineStates;
	std::vector<int> levels;
	/// Style writes are sequential from here; `StartStyling` sets it.
	Sci_PositionU stylePos = 0;

	int SCI_METHOD Version() const override { return dvRelease4; }
	void SCI_METHOD SetErrorStatus(int) override {}
	Sci_Position SCI_METHOD Length() const override { return static_cast<Sci_Position>(len); }
	void SCI_METHOD GetCharRange(char *buffer, Sci_Position position, Sci_Position lengthRetrieve) const override {
		if (position < 0 || lengthRetrieve < 0)
			return;
		const Sci_PositionU end = std::min<Sci_PositionU>(position + lengthRetrieve, len);
		for (Sci_PositionU i = position; i < end; i++)
			buffer[i - position] = text[i];
	}
	char SCI_METHOD StyleAt(Sci_Position position) const override {
		if (position < 0 || static_cast<Sci_PositionU>(position) >= styles.size())
			return 0;
		return styles[position];
	}
	Sci_Position SCI_METHOD LineFromPosition(Sci_Position position) const override {
		if (position <= 0)
			return 0;
		Sci_Position line = 0;
		for (Sci_PositionU i = 0; i < static_cast<Sci_PositionU>(position) && i < len; i++) {
			if (text[i] == '\n')
				line++;
		}
		return line;
	}
	Sci_Position SCI_METHOD LineStart(Sci_Position line) const override {
		if (line <= 0)
			return 0;
		Sci_Position cur = 0;
		for (Sci_PositionU i = 0; i < len; i++) {
			if (text[i] == '\n') {
				cur++;
				if (cur == line)
					return static_cast<Sci_Position>(i + 1);
			}
		}
		return static_cast<Sci_Position>(len);
	}
	Sci_Position SCI_METHOD LineEnd(Sci_Position line) const override {
		const Sci_Position start = LineStart(line);
		Sci_PositionU i = start;
		while (i < len && text[i] != '\n')
			i++;
		return static_cast<Sci_Position>(i);
	}
	int SCI_METHOD GetLevel(Sci_Position line) const override {
		if (line < 0 || static_cast<size_t>(line) >= levels.size())
			return 0;
		return levels[line];
	}
	int SCI_METHOD SetLevel(Sci_Position line, int level) override {
		if (line >= 0 && static_cast<size_t>(line) < levels.size())
			levels[line] = level;
		return 0;
	}
	int SCI_METHOD GetLineState(Sci_Position line) const override {
		if (line < 0 || static_cast<size_t>(line) >= lineStates.size())
			return 0;
		return lineStates[line];
	}
	int SCI_METHOD SetLineState(Sci_Position line, int state) override {
		if (line >= 0 && static_cast<size_t>(line) < lineStates.size())
			lineStates[line] = state;
		return 0;
	}
	void SCI_METHOD StartStyling(Sci_Position position) override { stylePos = position; }
	bool SCI_METHOD SetStyleFor(Sci_Position length, char style) override {
		for (Sci_Position i = 0; i < length; i++) {
			if (stylePos + i < styles.size())
				styles[stylePos + i] = style;
		}
		stylePos += length;
		return true;
	}
	bool SCI_METHOD SetStyles(Sci_Position length, const char *stylesIn) override {
		for (Sci_Position i = 0; i < length; i++) {
			if (stylePos + i < styles.size())
				styles[stylePos + i] = stylesIn[i];
		}
		stylePos += length;
		return true;
	}
	void SCI_METHOD DecorationSetCurrentIndicator(int) override {}
	void SCI_METHOD DecorationFillRange(Sci_Position, int, Sci_Position) override {}
	void SCI_METHOD ChangeLexerState(Sci_Position, Sci_Position) override {}
	int SCI_METHOD CodePage() const override { return SC_CP_UTF8; }
	bool SCI_METHOD IsDBCSLeadByte(char) const override { return false; }
	const char *SCI_METHOD BufferPointer() override { return text; }
	int SCI_METHOD GetLineIndentation(Sci_Position line) override {
		const Sci_Position start = LineStart(line);
		int n = 0;
		for (Sci_PositionU i = start; i < len && (text[i] == ' ' || text[i] == '\t'); i++)
			n++;
		return n;
	}
	Sci_Position SCI_METHOD GetRelativePosition(Sci_Position positionStart, Sci_Position characterOffset) const override {
		// Positions are bytes and the buffer is UTF-8, so a character step means
		// skipping continuation bytes.
		Sci_Position p = positionStart;
		const int dir = characterOffset < 0 ? -1 : 1;
		for (Sci_Position n = 0; n != characterOffset; n += dir) {
			p += dir;
			if (p < 0 || static_cast<Sci_PositionU>(p) > len)
				return -1;
			while (static_cast<Sci_PositionU>(p) < len && dir > 0 && (static_cast<unsigned char>(text[p]) & 0xC0) == 0x80)
				p++;
			while (p > 0 && dir < 0 && (static_cast<unsigned char>(text[p - 1]) & 0xC0) == 0x80)
				p--;
		}
		return p;
	}
	int SCI_METHOD GetCharacterAndWidth(Sci_Position position, Sci_Position *pWidth) const override {
		if (position < 0 || static_cast<Sci_PositionU>(position) >= len) {
			if (pWidth)
				*pWidth = 1;
			return 0;
		}
		const unsigned char c = static_cast<unsigned char>(text[position]);
		int width = 1;
		if (c < 0x80)
			width = 1;
		else if ((c & 0xE0) == 0xC0)
			width = 2;
		else if ((c & 0xF0) == 0xE0)
			width = 3;
		else if ((c & 0xF8) == 0xF0)
			width = 4;
		if (pWidth)
			*pWidth = width;
		// The interface returns a UTF-32 code point.
		unsigned int cp = c;
		if (width == 2)
			cp = ((c & 0x1F) << 6) | (static_cast<unsigned char>(text[position + 1]) & 0x3F);
		else if (width == 3)
			cp = ((c & 0x0F) << 12) | ((static_cast<unsigned char>(text[position + 1]) & 0x3F) << 6) |
				 (static_cast<unsigned char>(text[position + 2]) & 0x3F);
		else if (width == 4)
			cp = ((c & 0x07) << 18) | ((static_cast<unsigned char>(text[position + 1]) & 0x3F) << 12) |
				 ((static_cast<unsigned char>(text[position + 2]) & 0x3F) << 6) |
				 (static_cast<unsigned char>(text[position + 3]) & 0x3F);
		return static_cast<int>(cp);
	}
};

/// The number of lines a buffer holds, which is what the line-state arrays are
/// sized for.
size_t CountLines(const char *text, Sci_PositionU len) {
	size_t lines = 1;
	for (Sci_PositionU i = 0; i < len; i++) {
		if (text[i] == '\n')
			lines++;
	}
	return lines + 8;
}

}	// namespace

extern "C" {

/// How many lexers Lexilla was built with.
int lex_shim_count() {
	return GetLexerCount();
}

/// The lexer's own name, e.g. "cpp". Returns 0 on success.
int lex_shim_name(int index, char *out, int outlen) {
	if (index < 0 || outlen <= 0)
		return -1;
	out[0] = 0;
	GetLexerName(static_cast<unsigned int>(index), out, outlen);
	return out[0] ? 0 : -1;
}

/// Style `text` (UTF-8, `len` bytes) with the named lexer, writing one style byte
/// per byte of input into `styles`, which must be at least `len` bytes.
///
/// Returns 0 on success. A lexer that does not exist, and a lexer that throws,
/// both return non-zero: the caller falls back to plain text, which is what a
/// syntax highlighter must do when it cannot highlight.
int lex_shim_style(const char *lexerName, const char *text, int len, char *styles) {
	if (!lexerName || !text || !styles || len < 0)
		return -1;
	ILexer5 *lexer = CreateLexer(lexerName);
	if (!lexer)
		return -2;
	BufferDoc doc;
	doc.text = text;
	doc.len = static_cast<Sci_PositionU>(len);
	doc.styles.assign(static_cast<size_t>(len), 0);
	const size_t lines = CountLines(text, static_cast<Sci_PositionU>(len));
	doc.lineStates.assign(lines, 0);
	doc.levels.assign(lines, 0);
	int rc = 0;
	try {
// The lexers read their keyword lists and options from properties. The
		// defaults are what Scintilla ships, and they are enough: a keyword list
		// left empty makes the lexer style identifiers as plain text, which is a
		// real limitation and is why the semantic-name mapping below matters.
		doc.StartStyling(0);
		lexer->Lex(0, static_cast<Sci_PositionU>(len), 0, &doc);
		for (int i = 0; i < len; i++)
			styles[i] = doc.styles[static_cast<size_t>(i)];
	} catch (...) {
		rc = -3;
	}
	lexer->Release();
	return rc;
}

/// The semantic name of a style number for a lexer - "keyword", "comment",
/// "number", "string" - which is the only mapping that is stable across lexers.
/// Returns 0 on success; a lexer with no name for that style returns -1.
int lex_shim_style_name(const char *lexerName, int style, char *out, int outlen) {
	if (!lexerName || !out || outlen <= 0)
		return -1;
	out[0] = 0;
	ILexer5 *lexer = CreateLexer(lexerName);
	if (!lexer)
		return -2;
	int rc = 0;
	try {
		const char *n = lexer->NameOfStyle(style);
		if (n && *n) {
			strncpy(out, n, outlen - 1);
			out[outlen - 1] = 0;
		} else {
			rc = -1;
		}
	} catch (...) {
		rc = -3;
	}
	lexer->Release();
	return rc;
}

/// The language name for a lexer, e.g. "CPP" for "cpp". Returns 0 on success.
int lex_shim_language(const char *lexerName, char *out, int outlen) {
	if (!lexerName || !out || outlen <= 0)
		return -1;
	out[0] = 0;
	ILexer5 *lexer = CreateLexer(lexerName);
	if (!lexer)
		return -2;
	int rc = 0;
	try {
		const char *n = lexer->GetName();
		if (n && *n) {
			strncpy(out, n, outlen - 1);
			out[outlen - 1] = 0;
		} else {
			rc = -1;
		}
	} catch (...) {
		rc = -3;
	}
	lexer->Release();
	return rc;
}

}	// extern "C"
