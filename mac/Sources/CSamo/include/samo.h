/* samo's speech core. Implemented in Rust: core/src/ffi.rs.
 *
 * Strings are UTF-8. A returned char* belongs to the caller: free it with samo_string_free. */
#ifndef SAMO_H
#define SAMO_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct samo_engine samo_engine;

/* Called on the engine's own thread with one event as JSON, valid during the call:
 *   {"type":"ready","languages":["en"]}
 *   {"type":"missing","packs":["vad","en-ru-uk"]}      install these, then configure again
 *   {"type":"language","id":1,"language":"en"}         with several languages: the one this dictation is in
 *   {"type":"partial","id":1,"text":"...","unsure":5}  the whole preview, replaces the previous one; its last
 *                                                      `unsure` characters (Unicode scalars) may still change
 *   {"type":"final","id":1,"text":"...","language":"en","audio_seconds":4.2,"wait_ms":80}
 *   {"type":"unlisted","id":1,"language":"ru"}         after "final": it was surely in a language that is not switched on
 *   {"type":"error","id":1,"message":"..."}            id 0: not about a dictation */
typedef void (*samo_callback)(void *ctx, const char *json);

samo_engine *samo_engine_new(samo_callback callback, void *ctx);
/* Waits for the worker to end; no callback comes after it returns. Don't call it from the callback. */
void samo_engine_free(samo_engine *e);

/* Loads the models for a configuration (fields of Config in core/src/engine.rs). NULL, or why the JSON is invalid.
 * The outcome comes as an event. */
char *samo_engine_configure(const samo_engine *e, const char *json);

/* These return at once. pcm: mono, 16 kHz, [-1, 1]. id comes back in the events. */
void samo_engine_start(const samo_engine *e, uint64_t id);
void samo_engine_push(const samo_engine *e, const float *pcm, size_t n);
/* What is on the screen during dictation id, nearest to the cursor first. Its names are listened for. */
void samo_engine_screen(const samo_engine *e, uint64_t id, const char *text);
void samo_engine_finish(const samo_engine *e);
void samo_engine_cancel(const samo_engine *e);

/* Every model file with its download address, as JSON. */
char *samo_catalog(void);
/* Checks a downloaded file and unpacks it into models_dir. NULL, or what went wrong. */
char *samo_install_pack(const char *download, const char *pack_id, const char *models_dir);

/* Joins a dictation to the text around the cursor (spaces, capital, full stop). before / after: what is there, or "". */
char *samo_fit(const char *text, const char *before, const char *after, const char *language);
/* What the user corrected in a dictation. old: the whole field right after `dictated` went into it, now: the field now.
 * JSON [{"from":"Nilufer","to":"Nilufar","name":true}], name: has a capital that its place in the sentence does not
 * explain. NULL when the dictation is not in the field (any more). */
char *samo_corrections(const char *old, const char *now, const char *dictated);
/* Whether a language model's polished version still says what was said. */
bool samo_is_faithful(const char *said, const char *polished);

/* Counting use, unless the user turns it off. See core/src/usage.rs, which has the names to count. From any thread; u may be NULL. */
typedef struct samo_usage samo_usage;
/* Where to send it, NULL if this copy of samo can't count. */
char *samo_usage_url(void);
/* alone: no other copy of samo was running a moment ago. */
const samo_usage *samo_usage_open(const char *file, bool alone);
void samo_usage_close(const samo_usage *u);
void samo_usage_allow(const samo_usage *u, bool yes);
void samo_usage_count(const samo_usage *u, const char *what);
void samo_usage_step(const samo_usage *u, const char *what);
void samo_usage_doing(const samo_usage *u, uint8_t what);
void samo_usage_froze(const samo_usage *u);
/* The next message as JSON, or NULL. After sending it, say with samo_usage_sent whether it got through. */
char *samo_usage_next(const samo_usage *u, const char *system, const char *region);
void samo_usage_sent(const samo_usage *u, bool done);

void samo_string_free(char *s);

#endif
