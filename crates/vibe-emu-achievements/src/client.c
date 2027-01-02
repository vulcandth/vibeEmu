/* Keep the layout of rcheevos records, its calling convention and its flags
 * on the C side of the boundary. All callbacks run on the player thread.
 * Public API: RetroAchievements/rcheevos v12.5.0 (MIT, see vendor/). */
#include <rc_client.h>
#include <rhash/md5.h>
#include <rc_util.h>
#include <limits.h>

extern uint64_t vibe_ra_millis(const void *);
extern uint32_t vibe_ra_read(const void *, uint32_t, uint8_t *, uint32_t);
extern void vibe_ra_request(const void *, const char *, const char *,
                            rc_client_server_callback_t, void *);
extern void vibe_ra_signed_in(const void *, const char *, const char *, const char *);
extern void vibe_ra_event(const void *, int, const char *, uint32_t);
extern void vibe_ra_unlocked(const void *, const char *, uint32_t, const char *);
extern void vibe_ra_indicator(const void *, int, uint32_t, const char *, const char *);
extern void vibe_ra_board(void *, const char *, const char *, const char *);
extern void vibe_ra_item(void *, uint32_t, const char *, const char *, uint32_t,
                         const char *, int, int, int, int, const char *);

/* Matched by the signal handler in ffi.rs. Never forward arbitrary API errors,
 * which can contain request details, to a notification or log. */
enum { LOGIN_REJECTED = 1, GAME, UNKNOWN_GAME, FAILED, DISCONNECTED = 6,
       RECONNECTED, SERVER_ERROR, COMPLETE, BOARD_STARTED, BOARD_FAILED, BOARD_SUBMITTED,
       BOARD_RANK };
enum { CHALLENGE = 1, MEASURED, TRACKER };

static rc_clock_t RC_CCONV millis(const rc_client_t *client) {
    return vibe_ra_millis(rc_client_get_userdata(client));
}

static uint32_t RC_CCONV read_memory(uint32_t address, uint8_t *out, uint32_t size,
                                      rc_client_t *client) {
    return vibe_ra_read(rc_client_get_userdata(client), address, out, size);
}

static void RC_CCONV request(const rc_api_request_t *request, rc_client_server_callback_t reply,
                             void *data, rc_client_t *client) {
    vibe_ra_request(rc_client_get_userdata(client), request->url, request->post_data, reply, data);
}

static void RC_CCONV event_handler(const rc_client_event_t *event, rc_client_t *client) {
    const void *ctx = rc_client_get_userdata(client);
    const rc_client_achievement_t *a = event->achievement;
    const rc_client_leaderboard_tracker_t *tracker = event->leaderboard_tracker;
    switch (event->type) {
        case RC_CLIENT_EVENT_ACHIEVEMENT_TRIGGERED:
            if (event->achievement)
                vibe_ra_unlocked(ctx, event->achievement->title, event->achievement->points,
                                 event->achievement->badge_url);
            break;
        case RC_CLIENT_EVENT_ACHIEVEMENT_CHALLENGE_INDICATOR_SHOW:
        case RC_CLIENT_EVENT_ACHIEVEMENT_CHALLENGE_INDICATOR_HIDE:
            if (a)
                vibe_ra_indicator(ctx, CHALLENGE, a->id,
                    event->type == RC_CLIENT_EVENT_ACHIEVEMENT_CHALLENGE_INDICATOR_SHOW ? a->title : NULL, NULL);
            break;
        case RC_CLIENT_EVENT_ACHIEVEMENT_PROGRESS_INDICATOR_SHOW:
        case RC_CLIENT_EVENT_ACHIEVEMENT_PROGRESS_INDICATOR_UPDATE:
            if (a)
                vibe_ra_indicator(ctx, MEASURED, 0, a->title, a->measured_progress);
            break;
        case RC_CLIENT_EVENT_ACHIEVEMENT_PROGRESS_INDICATOR_HIDE:
            vibe_ra_indicator(ctx, MEASURED, 0, NULL, NULL);
            break;
        case RC_CLIENT_EVENT_LEADERBOARD_TRACKER_SHOW:
        case RC_CLIENT_EVENT_LEADERBOARD_TRACKER_UPDATE:
        case RC_CLIENT_EVENT_LEADERBOARD_TRACKER_HIDE:
            if (tracker)
                vibe_ra_indicator(ctx, TRACKER, tracker->id,
                    event->type == RC_CLIENT_EVENT_LEADERBOARD_TRACKER_HIDE ? NULL : tracker->display, NULL);
            break;
        case RC_CLIENT_EVENT_LEADERBOARD_STARTED:
        case RC_CLIENT_EVENT_LEADERBOARD_FAILED:
        case RC_CLIENT_EVENT_LEADERBOARD_SUBMITTED:
            if (event->leaderboard)
                vibe_ra_event(ctx, event->type == RC_CLIENT_EVENT_LEADERBOARD_STARTED ? BOARD_STARTED :
                    event->type == RC_CLIENT_EVENT_LEADERBOARD_FAILED ? BOARD_FAILED : BOARD_SUBMITTED,
                    event->leaderboard->title, 0);
            break;
        case RC_CLIENT_EVENT_LEADERBOARD_SCOREBOARD:
            if (event->leaderboard_scoreboard)
                vibe_ra_event(ctx, BOARD_RANK, event->leaderboard_scoreboard->submitted_score,
                              event->leaderboard_scoreboard->new_rank);
            break;
        case RC_CLIENT_EVENT_DISCONNECTED:
            vibe_ra_event(ctx, DISCONNECTED, NULL, 0);
            break;
        case RC_CLIENT_EVENT_RECONNECTED:
            vibe_ra_event(ctx, RECONNECTED, NULL, 0);
            break;
        case RC_CLIENT_EVENT_SERVER_ERROR:
            vibe_ra_event(ctx, SERVER_ERROR, NULL, 0);
            break;
        case RC_CLIENT_EVENT_GAME_COMPLETED:
            vibe_ra_event(ctx, COMPLETE, NULL, 0);
            break;
    }
}

rc_client_t *vibe_ra_create(void *ctx, int hardcore) {
    rc_client_t *client = rc_client_create(read_memory, request);
    if (client) {
        rc_client_set_userdata(client, ctx);
        rc_client_set_get_time_millisecs_function(client, millis);
        rc_client_set_hardcore_enabled(client, hardcore);
        rc_client_set_allow_background_memory_reads(client, 0);
        rc_client_set_event_handler(client, event_handler);
    }
    return client;
}

static void RC_CCONV signed_in(int result, const char *error, rc_client_t *client, void *ctx) {
    const rc_client_user_t *user = rc_client_get_user_info(client);
    (void)error;
    if (result == RC_OK && user) {
        vibe_ra_signed_in(ctx, user->display_name, user->username, user->token);
    } else if (result == RC_EXPIRED_TOKEN || result == RC_INVALID_CREDENTIALS) {
        vibe_ra_event(ctx, LOGIN_REJECTED, NULL, 0);
    } else if (result == RC_ACCESS_DENIED) {
        vibe_ra_event(ctx, FAILED, "Access denied. Check that your email is verified on RetroAchievements.", 0);
    } else {
        vibe_ra_event(ctx, FAILED, "Could not sign in to RetroAchievements.", 0);
    }
}

void vibe_ra_login(rc_client_t *client, const char *name, const char *secret, int use_token) {
    void *ctx = rc_client_get_userdata(client);
    if (use_token)
        rc_client_begin_login_with_token(client, name, secret, signed_in, ctx);
    else
        rc_client_begin_login_with_password(client, name, secret, signed_in, ctx);
}

static void RC_CCONV loaded(int result, const char *error, rc_client_t *client, void *ctx) {
    const rc_client_game_t *game = rc_client_get_game_info(client);
    (void)error;
    if (result == RC_OK && game && game->id) {
        vibe_ra_event(ctx, GAME, game->title, game->id);
    } else if (result == RC_NO_GAME_LOADED || result == RC_NOT_FOUND || result == RC_OK) {
        vibe_ra_event(ctx, UNKNOWN_GAME, NULL, 0);
    } else {
        vibe_ra_event(ctx, FAILED, "Could not load achievements for this game.", 0);
    }
}

/* Both Game Boy systems identify the entire cartridge image. This is the
 * same digest implementation rcheevos uses for the Connect API. */
void vibe_ra_load(rc_client_t *client, const uint8_t *rom, size_t size) {
    md5_state_t state;
    uint8_t bytes[16];
    char hash[33];
    if (size == 0 || size > INT_MAX) {
        vibe_ra_event(rc_client_get_userdata(client), UNKNOWN_GAME, NULL, 0);
        return;
    }
    md5_init(&state);
    md5_append(&state, rom, (int)size);
    md5_finish(&state, bytes);
    rc_format_md5(hash, bytes);
    rc_client_begin_load_game(client, hash, loaded, rc_client_get_userdata(client));
}

int vibe_ra_list(rc_client_t *client, void *rows) {
    rc_client_achievement_list_t *list = rc_client_create_achievement_list(
        client, RC_CLIENT_ACHIEVEMENT_CATEGORY_CORE, RC_CLIENT_ACHIEVEMENT_LIST_GROUPING_PROGRESS);
    uint32_t i, j;
    if (!list)
        return 0;
    for (i = 0; i < list->num_buckets; ++i) {
        const rc_client_achievement_bucket_t *bucket = &list->buckets[i];
        for (j = 0; j < bucket->num_achievements; ++j) {
            const rc_client_achievement_t *a = bucket->achievements[j];
            vibe_ra_item(rows, a->id, a->title, a->description, a->points, a->measured_progress,
                         a->state == RC_CLIENT_ACHIEVEMENT_STATE_UNLOCKED,
                         a->state == RC_CLIENT_ACHIEVEMENT_STATE_DISABLED,
                         a->bucket == RC_CLIENT_ACHIEVEMENT_BUCKET_UNSYNCED,
                         a->bucket == RC_CLIENT_ACHIEVEMENT_BUCKET_ACTIVE_CHALLENGE,
                         a->state == RC_CLIENT_ACHIEVEMENT_STATE_UNLOCKED ? a->badge_url : a->badge_locked_url);
        }
    }
    rc_client_destroy_achievement_list(list);
    return 1;
}

void vibe_ra_leaderboards(rc_client_t *client, void *rows) {
    rc_client_leaderboard_list_t *list = rc_client_create_leaderboard_list(
        client, RC_CLIENT_LEADERBOARD_LIST_GROUPING_TRACKING);
    uint32_t i, j;
    if (!list)
        return;
    for (i = 0; i < list->num_buckets; ++i) {
        const rc_client_leaderboard_bucket_t *bucket = &list->buckets[i];
        for (j = 0; j < bucket->num_leaderboards; ++j) {
            const rc_client_leaderboard_t *board = bucket->leaderboards[j];
            vibe_ra_board(rows, board->title, board->description,
                          board->state == RC_CLIENT_LEADERBOARD_STATE_TRACKING ? board->tracker_value : NULL);
        }
    }
    rc_client_destroy_leaderboard_list(list);
}
