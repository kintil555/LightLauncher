// Small C shim over cubiomes so the Rust side never needs the layout of `Generator` (no bindgen/libclang).
#include "cubiomes/generator.h"
#include "cubiomes/finders.h"
#include "cubiomes/util.h"

#include <stdlib.h>
#include <string.h>

typedef struct
{
    Generator g;
    SurfaceNoise sn;
    uint64_t seed;
    int mc;
    int dim;
} LbGen;

LbGen *lb_new(int mc, uint32_t flags, uint64_t seed, int dim)
{
    LbGen *s = (LbGen *)calloc(1, sizeof(LbGen));
    if (!s)
        return NULL;
    setupGenerator(&s->g, mc, flags);
    applySeed(&s->g, dim, seed);
    initSurfaceNoise(&s->sn, dim, seed);
    s->seed = seed;
    s->mc = mc;
    s->dim = dim;
    return s;
}

void lb_free(LbGen *s)
{
    free(s);
}

/* Biome ids of a w*h area at `scale` (1, 4, 16, 64, 256); out[x + z*w]. y is 1:1 for scale 1, 1:4 otherwise. */
int lb_biomes(LbGen *s, int scale, int x, int z, int w, int h, int y, int *out)
{
    Range r = {scale, x, z, w, h, y, 1};
    int *cache = allocCache(&s->g, r);
    if (!cache)
        return -1;
    int err = genBiomes(&s->g, cache, r);
    if (!err)
        memcpy(out, cache, sizeof(int) * (size_t)w * (size_t)h);
    free(cache);
    return err;
}

/* Approximate surface height (blocks) of a w*h area at 1:4 scale; ids may be NULL. */
int lb_heights(LbGen *s, int x, int z, int w, int h, float *y, int *ids)
{
    return mapApproxHeight(y, ids, &s->g, &s->sn, x, z, w, h);
}

/* Region size of a structure type in chunks, 0 when the structure does not exist in this version/dimension. */
int lb_region_chunks(int stype, int mc, int dim)
{
    StructureConfig sc;
    if (!getStructureConfig(stype, mc, &sc))
        return 0;
    if (sc.dim != dim)
        return 0;
    return sc.regionSize;
}

/* Block position of the generation attempt in region (rx, rz) if the attempt passes the biome check. */
int lb_structure(LbGen *s, int stype, int rx, int rz, int *x, int *z)
{
    Pos p;
    if (!getStructurePos(stype, s->mc, s->seed, rx, rz, &p))
        return 0;
    if (!isViableStructurePos(stype, &s->g, p.x, p.z, 0))
        return 0;
    *x = p.x;
    *z = p.z;
    return 1;
}

void lb_spawn(LbGen *s, int *x, int *z)
{
    Pos p = getSpawn(&s->g);
    *x = p.x;
    *z = p.z;
}

/* 256 * RGB biome colours. */
void lb_colors(unsigned char *out)
{
    unsigned char c[256][3];
    initBiomeColors(c);
    memcpy(out, c, sizeof(c));
}

/* Maps a parsed Minecraft version to a cubiomes MCVersion. major 0 = beta/alpha, major > 1 = year-based (26.x). */
int lb_mc(int major, int minor, int patch)
{
    if (major == 0)
        return minor >= 8 ? MC_B1_8 : MC_B1_7;
    if (major > 1)
        return MC_NEWEST;
    switch (minor)
    {
    case 0: return MC_1_0;
    case 1: return MC_1_1;
    case 2: return MC_1_2;
    case 3: return MC_1_3;
    case 4: return MC_1_4;
    case 5: return MC_1_5;
    case 6: return MC_1_6;
    case 7: return MC_1_7;
    case 8: return MC_1_8;
    case 9: return MC_1_9;
    case 10: return MC_1_10;
    case 11: return MC_1_11;
    case 12: return MC_1_12;
    case 13: return MC_1_13;
    case 14: return MC_1_14;
    case 15: return MC_1_15;
    case 16: return patch <= 1 ? MC_1_16_1 : MC_1_16_5;
    case 17: return MC_1_17;
    case 18: return MC_1_18;
    case 19: return patch <= 2 ? MC_1_19_2 : MC_1_19_4;
    case 20: return MC_1_20;
    case 21: return patch <= 1 ? MC_1_21_1 : (patch <= 3 ? MC_1_21_3 : MC_1_21_WD);
    default: return MC_NEWEST;
    }
}

int lb_mc_newest(void)
{
    return MC_NEWEST;
}

int lb_mc_118(void)
{
    return MC_1_18;
}

const char *lb_biome_name(int mc, int id)
{
    return biome2str(mc, id);
}
