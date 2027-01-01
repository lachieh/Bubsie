#include <stdbool.h>
#include <stdint.h>
void bubsie_register(void (*callback)(uint64_t, const char *, const char *timer_api));
void bubsie_action(uint64_t id, const char *action, const char *value);
void bubsie_voice(uint64_t id, const char *action, const char *value, bool (*allowed)(uint64_t));
void bubsie_poll_background(void (*wake)(void));
void bubsie_cancel(uint64_t id);
void bubsie_register_settings(void (*open)(void));
void bubsie_register_picker(void (*show)(int64_t, const char *, const char *, const char *));
void bubsie_finish_picker(int64_t id, const char *value);
void bubsie_timers_allowed(bool allowed, bool supports_push);
void bubsie_reminders_allowed(bool allowed);
