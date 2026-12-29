#include <stdint.h>
void bubsie_register(void (*callback)(uint64_t, const char *));
void bubsie_action(uint64_t id, const char *action, const char *value);
