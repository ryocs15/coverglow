/* The few FreeType calls the app needs, with plain C types, so Rust doesn't have to copy
 * FreeType's struct layouts. Used only by src/draw/ft.rs. */
#include <stdio.h>
#include <stdlib.h>
#include <wchar.h>

#include <ft2build.h>
#include FT_FREETYPE_H
#include FT_COLOR_H
#include FT_GLYPH_H

typedef struct {
    int advance;                    /* 26.6 */
    int x_min, y_min, x_max, y_max; /* pixels */
    int left, top, width, rows, pitch, mode;
    const unsigned char *pixels;    /* valid until the next glyph of this face */
} CgGlyph;

typedef struct {
    int ascender, descender; /* 26.6 */
    int kerning;
} CgMetrics;

static unsigned long read_file(FT_Stream s, unsigned long at, unsigned char *to, unsigned long n) {
    FILE *f = (FILE *)s->descriptor.pointer;
    if (fseek(f, (long)at, SEEK_SET)) {
        return n ? 0 : 1; /* n = 0: a seek, 0 means it worked */
    }
    return n ? (unsigned long)fread(to, 1, n, f) : 0;
}

static void close_file(FT_Stream s) {
    fclose((FILE *)s->descriptor.pointer);
    free(s);
}

int cg_init(FT_Library *lib) { return FT_Init_FreeType(lib); }

static int set_size(FT_Face face, unsigned px, CgMetrics *m) {
    if (FT_Set_Pixel_Sizes(face, 0, px)) {
        FT_Done_Face(face);
        return 1;
    }
    m->ascender = (int)face->size->metrics.ascender;
    m->descender = (int)face->size->metrics.descender;
    m->kerning = FT_HAS_KERNING(face) != 0;
    return 0;
}

/* Opens by wide path: FreeType's own function can't open one with letters outside the ANSI code
 * page. The file is read as needed, not loaded whole (some fallback fonts are 20 MB). */
int cg_open(FT_Library lib, const wchar_t *path, unsigned px, FT_Face *face, CgMetrics *m) {
    FT_Open_Args args = {0};
    FT_Stream s;
    FILE *f;
    /* N: programs the app starts don't get the handle (they would keep the font file locked) */
    if (_wfopen_s(&f, path, L"rbN") || !f) {
        return 1;
    }
    s = (FT_Stream)calloc(1, sizeof(*s));
    if (!s) {
        fclose(f);
        return 1;
    }
    fseek(f, 0, SEEK_END);
    s->size = (unsigned long)ftell(f);
    s->descriptor.pointer = f;
    s->read = read_file;
    s->close = close_file;
    args.flags = FT_OPEN_STREAM;
    args.stream = s;
    if (FT_Open_Face(lib, &args, 0, face)) {
        return 1; /* FreeType has closed the stream */
    }
    return set_size(*face, px, m);
}

/* A font in memory; the data must outlive the face. */
int cg_open_memory(FT_Library lib, const unsigned char *data, long size, unsigned px, FT_Face *face, CgMetrics *m) {
    return FT_New_Memory_Face(lib, data, size, 0, face) || set_size(*face, px, m);
}

void cg_close(FT_Face face) { FT_Done_Face(face); }

unsigned cg_index(FT_Face face, unsigned ch) { return FT_Get_Char_Index(face, ch); }

/* Horizontal kerning in 26.6, 0 if there is none. */
int cg_kerning(FT_Face face, unsigned left, unsigned right) {
    FT_Vector d;
    return FT_Get_Kerning(face, left, right, FT_KERNING_DEFAULT, &d) ? 0 : (int)d.x;
}

void cg_ink(FT_Face face, unsigned char r, unsigned char g, unsigned char b) {
    FT_Color c;
    c.red = r;
    c.green = g;
    c.blue = b;
    c.alpha = 255;
    FT_Palette_Set_Foreground_Color(face, c);
}

/* render = 0: advance and box; 1: advance and bitmap. */
int cg_glyph(FT_Face face, unsigned index, int color, int render, CgGlyph *out) {
    int flags = (color ? FT_LOAD_COLOR : FT_LOAD_DEFAULT) | (render ? FT_LOAD_RENDER : 0);
    FT_GlyphSlot slot;
    if (FT_Load_Glyph(face, index, flags)) {
        return 1;
    }
    slot = face->glyph;
    out->advance = (int)slot->metrics.horiAdvance;
    if (!render) {
        FT_Glyph glyph;
        FT_BBox box;
        if (FT_Get_Glyph(slot, &glyph)) {
            return 1;
        }
        FT_Glyph_Get_CBox(glyph, FT_GLYPH_BBOX_PIXELS, &box);
        FT_Done_Glyph(glyph);
        out->x_min = (int)box.xMin;
        out->y_min = (int)box.yMin;
        out->x_max = (int)box.xMax;
        out->y_max = (int)box.yMax;
        return 0;
    }
    out->left = slot->bitmap_left;
    out->top = slot->bitmap_top;
    out->width = (int)slot->bitmap.width;
    out->rows = (int)slot->bitmap.rows;
    out->pitch = slot->bitmap.pitch;
    out->mode = slot->bitmap.pixel_mode;
    out->pixels = slot->bitmap.buffer;
    return 0;
}
