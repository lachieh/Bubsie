#include <stdbool.h>
#include <stdint.h>
void bubsie_register(void (*callback)(uint64_t, const char *));
void bubsie_action(uint64_t id, const char *action, const char *value);
void bubsie_cancel(uint64_t id);
void bubsie_register_settings(void (*open)(void));
void bubsie_register_picker(void (*show)(int64_t, const char *, const char *, const char *));
void bubsie_finish_picker(int64_t id, const char *value);
void bubsie_timers_allowed(bool allowed);
