#include <stdbool.h>
#include <stdint.h>
void bubsie_register(void (*callback)(uint64_t, const char *));
void bubsie_action(uint64_t id, const char *action, const char *value);
void bubsie_cancel(uint64_t id);
void bubsie_register_settings(void (*open)(void));
void bubsie_timers_allowed(bool allowed);
