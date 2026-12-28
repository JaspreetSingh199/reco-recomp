/* System font adapter. Only local Fontconfig files; no fonts shipped. */
#include <fontconfig/fontconfig.h>
#include <ft2build.h>
#include FT_FREETYPE_H
#include FT_TRUETYPE_TABLES_H
#include <stdint.h>
#include <stddef.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>

typedef struct {
    FT_Library library;
    FT_Face face;
} recoil_font;

static int ceil_px(FT_Pos value) { return (int)((value + 63) / 64); }

void recoil_font_close(recoil_font *font) {
    if (!font) return;
    if (font->face) FT_Done_Face(font->face);
    if (font->library) FT_Done_FreeType(font->library);
    free(font);
}

recoil_font *recoil_font_open(const char *family, int height, int width,
                             int weight, int italic, int32_t metrics[7],
                             char *resolved, size_t resolved_size) {
    if (height == 0 || height < -128 || height > 128 || width < 0 || width > 128) return NULL;
    recoil_font *font = calloc(1, sizeof(*font));
    if (!font) return NULL;
    FcPattern *query = FcPatternCreate();
    FcPattern *match = NULL;
    if (!query) goto fail;
    FcPatternAddString(query, FC_FAMILY, (const FcChar8 *)(family[0] ? family : "sans-serif"));
    int fc_weight = weight >= 800 ? FC_WEIGHT_EXTRABOLD :
                    weight >= 700 ? FC_WEIGHT_BOLD :
                    weight >= 600 ? FC_WEIGHT_DEMIBOLD :
                    weight >= 500 ? FC_WEIGHT_MEDIUM :
                    weight <= 300 ? FC_WEIGHT_LIGHT : FC_WEIGHT_REGULAR;
    FcPatternAddInteger(query, FC_WEIGHT, fc_weight);
    FcPatternAddInteger(query, FC_SLANT, italic ? FC_SLANT_ITALIC : FC_SLANT_ROMAN);
    FcConfigSubstitute(NULL, query, FcMatchPattern);
    FcDefaultSubstitute(query);
    FcResult result;
    match = FcFontMatch(NULL, query, &result);
    if (!match) goto fail;
    FcChar8 *path = NULL;
    int index = 0;
    if (FcPatternGetString(match, FC_FILE, 0, &path) != FcResultMatch) goto fail;
    FcPatternGetInteger(match, FC_INDEX, 0, &index);
    if (FT_Init_FreeType(&font->library) || FT_New_Face(font->library, (const char *)path, index, &font->face)) goto fail;
    if (FT_Select_Charmap(font->face, FT_ENCODING_UNICODE)) goto fail;
    FT_Face face = font->face;
    int em = abs(height);
    if (FT_Set_Pixel_Sizes(face, 0, em)) goto fail;
    /* Positive LOGFONT height selects cell height; negative selects em height. */
    if (height > 0) {
        int cell = ceil_px(face->size->metrics.ascender) + ceil_px(-face->size->metrics.descender);
        if (cell > 0) em = (em * height + cell / 2) / cell;
        if (em < 1) em = 1;
        if (FT_Set_Pixel_Sizes(face, 0, em)) goto fail;
    }
    TT_OS2 *os2 = (TT_OS2 *)FT_Get_Sfnt_Table(face, ft_sfnt_os2);
    int avg = os2 && os2->xAvgCharWidth > 0 ?
        ceil_px(FT_MulFix(os2->xAvgCharWidth, face->size->metrics.x_scale)) : (em + 1) / 2;
    if (avg < 1) avg = 1;
    if (width) {
        int x = (em * width + avg / 2) / avg;
        if (x < 1) x = 1;
        if (x > 256 || FT_Set_Pixel_Sizes(face, x, em)) goto fail;
        avg = width;
    }
    int ascent = ceil_px(face->size->metrics.ascender);
    int descent = ceil_px(-face->size->metrics.descender);
    if (ascent < 1 || descent < 0 || ascent + descent > 256) goto fail;
    int line = ceil_px(face->size->metrics.height);
    metrics[0] = ascent + descent;
    metrics[1] = ascent;
    metrics[2] = descent;
    metrics[3] = line > ascent + descent ? line - ascent - descent : 0;
    metrics[4] = avg;
    metrics[5] = ceil_px(face->size->metrics.max_advance);
    metrics[6] = ascent + descent > em ? ascent + descent - em : 0;
    if (resolved_size) snprintf(resolved, resolved_size, "%s / %s",
        face->family_name ? face->family_name : "?", face->style_name ? face->style_name : "?");
    FcPatternDestroy(match);
    FcPatternDestroy(query);
    return font;
fail:
    if (match) FcPatternDestroy(match);
    if (query) FcPatternDestroy(query);
    recoil_font_close(font);
    return NULL;
}

/* One byte per pixel, 0 or 255. Monochrome deliberately preserves exact
 * packed color keys rather than introducing blended fringe pixels. */
int recoil_font_glyph(recoil_font *font, uint32_t codepoint, int32_t out[5],
                     uint8_t *pixels, size_t capacity) {
    FT_Face face = font->face;
    FT_UInt glyph = FT_Get_Char_Index(face, codepoint);
    if (!glyph || FT_Load_Glyph(face, glyph, FT_LOAD_TARGET_MONO | FT_LOAD_MONOCHROME)
               || FT_Render_Glyph(face->glyph, FT_RENDER_MODE_MONO)) return 0;
    FT_GlyphSlot slot = face->glyph;
    FT_Bitmap *bitmap = &slot->bitmap;
    if (bitmap->width > 256 || bitmap->rows > 256 ||
        (size_t)bitmap->width * bitmap->rows > capacity) return 0;
    out[0] = (int32_t)((slot->advance.x + 32) / 64);
    out[1] = slot->bitmap_left;
    out[2] = slot->bitmap_top;
    out[3] = bitmap->width;
    out[4] = bitmap->rows;
    if (out[0] < 0 || out[0] > 512) return 0;
    if (!bitmap->width || !bitmap->rows) return 1;
    if (bitmap->pixel_mode != FT_PIXEL_MODE_MONO || !bitmap->buffer || bitmap->pitch == 0 ||
        (size_t)abs(bitmap->pitch) < (bitmap->width + 7) / 8) return 0;
    for (unsigned y = 0; y < bitmap->rows; y++) {
        const uint8_t *row = bitmap->buffer + (ptrdiff_t)y * bitmap->pitch;
        for (unsigned x = 0; x < bitmap->width; x++)
            pixels[(size_t)y * bitmap->width + x] = (row[x / 8] & (0x80 >> (x % 8))) ? 255 : 0;
    }
    return 1;
}
