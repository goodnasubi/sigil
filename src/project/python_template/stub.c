/* Sigil の Python 束縛の C の皮（生成物。ADR 0099 決定 1・4・6）。
 * 要求の検査・取っ手の台帳・応答の組み立てを行い、Sigil の関数は sigil_py_enter（専用スタック）で呼ぶ。 */
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#define N_ENTRIES @@N@@
#define VERSION 1u
#define MAX_SLOTS (1u << 20)

#define OP_START 1
#define OP_CALL 2
#define OP_COPY 3
#define OP_RELEASE 4
#define OP_END 5

#define FAIL_TYPE 1
#define FAIL_CONTRACT 2
#define FAIL_RESULT 3
#define FAIL_LIMIT 5
#define FAIL_ABORT 6
#define FAIL_REFERENCE 7

static const uint8_t DIGEST[32] = {@@DIGEST@@};
static const uint64_t ARITY[N_ENTRIES] = {@@ARITY@@};
static const uint64_t LIMIT[N_ENTRIES] = {@@LIMIT@@};
static const uint32_t HANDLE_TYPE[N_ENTRIES] = {@@HANDLE_TYPE@@};
static const uint32_t PARAM_OFF[N_ENTRIES + 1] = {@@PARAM_OFF@@};
static const uint32_t PARAM_TYPE[] = {@@PARAM_TYPE@@};
static const char *const NAME[N_ENTRIES] = {@@NAMES@@};

extern int64_t sigil_py_enter(uint64_t which, const uint8_t *req, uint64_t len, int64_t *out);

typedef struct {
    int64_t word; /* Sigil の Bytes（先頭 4 バイトは応答のタグ。残りが値の符号化） */
    uint32_t type;
    uint64_t gen;
    uint64_t seq;
    uint64_t limit;
    int live;
} Slot;

static Slot *slots;
static uint64_t nslots;
static uint64_t cap_slots;
static uint64_t *free_list;
static uint64_t nfree;
static uint64_t cap_free;
static uint64_t next_seq;
static int started;
static int closed;
static uint64_t session;

static uint32_t rd32(const uint8_t *p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

static uint64_t rd64(const uint8_t *p) {
    return (uint64_t)rd32(p) | ((uint64_t)rd32(p + 4) << 32);
}

static void wr32(uint8_t *p, uint32_t v) {
    for (int i = 0; i < 4; i++) p[i] = (uint8_t)(v >> (8 * i));
}

static void wr64(uint8_t *p, uint64_t v) {
    for (int i = 0; i < 8; i++) p[i] = (uint8_t)(v >> (8 * i));
}

static const uint8_t *bytes_data(int64_t word) { return *(const uint8_t *const *)(uintptr_t)word; }
static uint64_t bytes_len(int64_t word) { return (uint64_t) * (const int64_t *)((uintptr_t)word + 8); }

static void sigil_free(int64_t word) {
    int64_t res[5] = {0, 0, 0, 0, 0};
    sigil_py_enter(N_ENTRIES, (const uint8_t *)(uintptr_t)word, 0, res);
}

/* 失敗の応答: タグ 1（u32）、種別（u32）、詳細の長さ（u64）、詳細（関数名・改行・理由・改行・追加のバイト列）。
 * 上限に収まらなければ詳細を捨てる（種別は残す）。 */
static int32_t fail(uint8_t *out, uint64_t *written, uint64_t limit, uint32_t kind, const char *name,
                    const char *reason, const uint8_t *extra, uint64_t extra_len) {
    uint64_t nl = strlen(name), rl = strlen(reason);
    uint64_t dlen = nl + 1 + rl + 1 + extra_len;
    if (16 + dlen > limit) dlen = 0;
    wr32(out, 1);
    wr32(out + 4, kind);
    wr64(out + 8, dlen);
    if (dlen) {
        uint8_t *d = out + 16;
        memcpy(d, name, nl);
        d[nl] = '\n';
        memcpy(d + nl + 1, reason, rl);
        d[nl + 1 + rl] = '\n';
        if (extra_len) memcpy(d + nl + rl + 2, extra, extra_len);
    }
    *written = 16 + dlen;
    return 0;
}

static Slot *find_slot(const uint8_t *key, const char **reason) {
    if (rd64(key) != session) {
        *reason = "session";
        return NULL;
    }
    uint64_t index = rd64(key + 8), gen = rd64(key + 16);
    if (index >= nslots) {
        *reason = "unknown";
        return NULL;
    }
    Slot *s = &slots[index];
    if (!s->live) {
        *reason = "released";
        return NULL;
    }
    if (s->gen != gen) {
        *reason = "stale";
        return NULL;
    }
    return s;
}

static void release_slot(uint64_t index) {
    Slot *s = &slots[index];
    int64_t word = s->word;
    s->live = 0;
    s->word = 0;
    s->gen += 1;
    sigil_free(word);
    /* 世代が周回するスロットは再利用しない（廃止）。 */
    if (s->gen == UINT64_MAX) return;
    if (nfree == cap_free) {
        uint64_t n = cap_free ? cap_free * 2 : 16;
        uint64_t *f = realloc(free_list, n * sizeof *f);
        if (!f) return;
        free_list = f;
        cap_free = n;
    }
    free_list[nfree++] = index;
}

/* 取っ手を作る。失敗（上限・確保）は 0。 */
static int make_slot(int64_t word, uint32_t type, uint64_t limit, uint64_t *index, uint64_t *gen) {
    uint64_t i;
    if (nfree) {
        i = free_list[--nfree];
    } else {
        if (nslots >= MAX_SLOTS) return 0;
        if (nslots == cap_slots) {
            uint64_t n = cap_slots ? cap_slots * 2 : 16;
            Slot *s = realloc(slots, n * sizeof *s);
            if (!s) return 0;
            slots = s;
            cap_slots = n;
        }
        i = nslots++;
        memset(&slots[i], 0, sizeof slots[i]);
        slots[i].gen = 1;
    }
    Slot *s = &slots[i];
    s->word = word;
    s->type = type;
    s->seq = next_seq++;
    s->limit = limit;
    s->live = 1;
    *index = i;
    *gen = s->gen;
    return 1;
}

static int by_seq_desc(const void *a, const void *b) {
    uint64_t x = slots[*(const uint64_t *)a].seq, y = slots[*(const uint64_t *)b].seq;
    return x < y ? 1 : (x > y ? -1 : 0);
}

static int32_t do_call(const uint8_t *data, uint64_t dlen, uint8_t *out, uint64_t cap, uint64_t *written) {
    if (dlen < 12) return 1;
    uint32_t f = rd32(data);
    if (f >= N_ENTRIES) return 1;
    if (rd64(data + 4) != ARITY[f]) return 1;
    uint64_t pos = 12;
    for (uint64_t i = 0; i < ARITY[f]; i++) {
        if (dlen - pos < 12) return 1;
        uint32_t tag = rd32(data + pos);
        uint64_t l = rd64(data + pos + 4);
        pos += 12;
        if (l > dlen - pos) return 1;
        if (tag == 2 ? l != 24 : tag != 1) return 1;
        pos += l;
    }
    if (pos != dlen) return 1;
    uint64_t limit = LIMIT[f];
    if (cap < limit) return 2;
    if (closed) return fail(out, written, limit, FAIL_REFERENCE, NAME[f], "closed", NULL, 0);

    /* 取っ手の引数を台帳の値に置き換えた、Sigil への要求（引数ごとに u64 の長さと値）。 */
    uint64_t total = 0;
    pos = 12;
    for (uint64_t i = 0; i < ARITY[f]; i++) {
        uint32_t tag = rd32(data + pos);
        uint64_t l = rd64(data + pos + 4);
        const uint8_t *body = data + pos + 12;
        pos += 12 + l;
        if (tag == 1) {
            total += 8 + l;
            continue;
        }
        const char *reason = "";
        Slot *s = find_slot(body, &reason);
        if (!s) return fail(out, written, limit, FAIL_REFERENCE, NAME[f], reason, NULL, 0);
        if (s->type != PARAM_TYPE[PARAM_OFF[f] + i])
            return fail(out, written, limit, FAIL_TYPE, NAME[f], "handle-type", NULL, 0);
        total += 8 + bytes_len(s->word) - 4;
    }
    uint8_t *req = malloc(total ? total : 1);
    if (!req) return fail(out, written, limit, FAIL_LIMIT, NAME[f], "memory", NULL, 0);
    uint64_t w = 0;
    pos = 12;
    for (uint64_t i = 0; i < ARITY[f]; i++) {
        uint32_t tag = rd32(data + pos);
        uint64_t l = rd64(data + pos + 4);
        const uint8_t *body = data + pos + 12;
        pos += 12 + l;
        if (tag == 1) {
            wr64(req + w, l);
            memcpy(req + w + 8, body, l);
            w += 8 + l;
        } else {
            const char *reason = "";
            Slot *s = find_slot(body, &reason);
            uint64_t n = bytes_len(s->word) - 4;
            wr64(req + w, n);
            memcpy(req + w + 8, bytes_data(s->word) + 4, n);
            w += 8 + n;
        }
    }

    int64_t res[5] = {0, 0, 0, 0, 0};
    int64_t rc = sigil_py_enter(f, req, total, res);
    free(req);
    if (rc != 0) return fail(out, written, limit, FAIL_LIMIT, NAME[f], "stack", NULL, 0);
    if (res[1] != 0) {
        const uint8_t *msg = (const uint8_t *)(uintptr_t)res[2];
        uint64_t ml = (uint64_t)res[3];
        switch (res[4]) {
        case 0: return fail(out, written, limit, FAIL_CONTRACT, NAME[f], "precondition", msg, ml);
        case 1: return fail(out, written, limit, FAIL_CONTRACT, NAME[f], "postcondition", msg, ml);
        case 5: return fail(out, written, limit, FAIL_LIMIT, NAME[f], "stack", msg, ml);
        case 6: return fail(out, written, limit, FAIL_LIMIT, NAME[f], "resource", msg, ml);
        default: return fail(out, written, limit, FAIL_ABORT, NAME[f], "stop", msg, ml);
        }
    }
    int64_t word = res[0];
    uint64_t blen = bytes_len(word);
    const uint8_t *buf = bytes_data(word);
    if (blen < 4) {
        sigil_free(word);
        return fail(out, written, limit, FAIL_ABORT, NAME[f], "response", NULL, 0);
    }
    uint32_t tag = rd32(buf);
    if (tag == 0 || tag == 1) {
        if (blen > limit) {
            uint32_t kind = tag == 1 && blen >= 8 ? rd32(buf + 4) : FAIL_LIMIT;
            sigil_free(word);
            /* Err の内容が上限を超えるときは、元の失敗種別ではなく容量超過として返す（決定 1）。 */
            if (tag == 1 && kind != FAIL_RESULT) {
                wr32(out, 1);
                wr32(out + 4, kind);
                wr64(out + 8, 0);
                *written = 16;
                return 0;
            }
            return fail(out, written, limit, FAIL_LIMIT, NAME[f], "response", NULL, 0);
        }
        memcpy(out, buf, blen);
        *written = blen;
        sigil_free(word);
        return 0;
    }
    if (tag == 2) {
        uint64_t index, gen;
        if (limit < 24) {
            sigil_free(word);
            return fail(out, written, limit, FAIL_LIMIT, NAME[f], "response", NULL, 0);
        }
        if (!make_slot(word, HANDLE_TYPE[f], limit, &index, &gen)) {
            sigil_free(word);
            return fail(out, written, limit, FAIL_LIMIT, NAME[f], "handles", NULL, 0);
        }
        wr32(out, 3);
        wr32(out + 4, HANDLE_TYPE[f]);
        wr64(out + 8, index);
        wr64(out + 16, gen);
        *written = 24;
        return 0;
    }
    sigil_free(word);
    return fail(out, written, limit, FAIL_ABORT, NAME[f], "response", NULL, 0);
}

__attribute__((visibility("default")))
int32_t sigil_py_v1(const uint8_t *req, uint64_t len, uint8_t *out, uint64_t cap, uint64_t *written) {
    *written = 0;
    if (len < 40 || rd32(req) != VERSION) return 1;
    for (int i = 0; i < 32; i++) {
        if (req[4 + i] != DIGEST[i]) return 1;
    }
    uint32_t op = rd32(req + 36);
    const uint8_t *data = req + 40;
    uint64_t dlen = len - 40;
    if (op == OP_START) {
        if (dlen != 8 || started) return 1;
        if (cap < 16) return 2;
        started = 1;
        session = rd64(data);
        wr32(out, 0);
        *written = 4;
        return 0;
    }
    if (op < OP_START || op > OP_END || !started) return 1;
    switch (op) {
    case OP_CALL:
        return do_call(data, dlen, out, cap, written);
    case OP_COPY:
    case OP_RELEASE: {
        if (dlen != 24) return 1;
        if (cap < 16) return 2;
        const char *reason = "";
        Slot *s = closed ? NULL : find_slot(data, &reason);
        if (closed) reason = "closed";
        if (!s) return fail(out, written, cap, FAIL_REFERENCE, "", reason, NULL, 0);
        if (op == OP_RELEASE) {
            release_slot(rd64(data + 8));
            wr32(out, 0);
            *written = 4;
            return 0;
        }
        uint64_t blen = bytes_len(s->word);
        if (cap < s->limit) return 2;
        if (blen > s->limit) return fail(out, written, s->limit, FAIL_LIMIT, "", "response", NULL, 0);
        memcpy(out, bytes_data(s->word), blen);
        wr32(out, 0);
        *written = blen;
        return 0;
    }
    default: /* OP_END */
        if (dlen != 0) return 1;
        if (cap < 16) return 2;
        {
            uint64_t live = 0;
            uint64_t *order = nslots ? malloc(nslots * sizeof *order) : NULL;
            for (uint64_t i = 0; i < nslots; i++) {
                if (slots[i].live) order[live++] = i;
            }
            if (live) qsort(order, live, sizeof *order, by_seq_desc);
            for (uint64_t i = 0; i < live; i++) release_slot(order[i]);
            free(order);
            closed = 1;
            wr32(out, 0);
            wr64(out + 4, live);
            *written = 12;
        }
        return 0;
    }
}
