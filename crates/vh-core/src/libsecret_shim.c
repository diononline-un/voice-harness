#include <libsecret/secret.h>
#include <gio/gio.h>
#include <stdlib.h>
#include <string.h>

static const SecretSchema VH_SECRET_SCHEMA = {
    "app.voiceharness.Secret",
    SECRET_SCHEMA_NONE,
    {
        { "key", SECRET_SCHEMA_ATTRIBUTE_STRING },
        { NULL, 0 },
    }
};

/*
 * Fast, strictly non-blocking probe verifying:
 *   1. Session D-Bus connection is reachable within 150 ms.
 *   2. org.freedesktop.secrets already has an active owner (no D-Bus auto-launch hang).
 *   3. The default Secret Service collection exists and is UNLOCKED (Locked == false),
 *      preventing interactive keyring unlock prompts in headless CI or locked sessions.
 */
int vh_libsecret_is_ready(void) {
    GError *err = NULL;
    GDBusConnection *bus = g_bus_get_sync(G_BUS_TYPE_SESSION, NULL, &err);
    if (bus == NULL || err != NULL) {
        if (err != NULL) {
            g_error_free(err);
        }
        if (bus != NULL) {
            g_object_unref(bus);
        }
        return 0;
    }

    GVariant *owner_res = g_dbus_connection_call_sync(
        bus,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        g_variant_new("(s)", "org.freedesktop.secrets"),
        G_VARIANT_TYPE("(b)"),
        G_DBUS_CALL_FLAGS_NONE,
        150,
        NULL,
        &err
    );
    if (owner_res == NULL || err != NULL) {
        if (err != NULL) {
            g_error_free(err);
        }
        if (owner_res != NULL) {
            g_variant_unref(owner_res);
        }
        g_object_unref(bus);
        return 0;
    }

    gboolean has_owner = FALSE;
    g_variant_get(owner_res, "(b)", &has_owner);
    g_variant_unref(owner_res);
    if (!has_owner) {
        g_object_unref(bus);
        return 0;
    }

    GVariant *locked_res = g_dbus_connection_call_sync(
        bus,
        "org.freedesktop.secrets",
        "/org/freedesktop/secrets/aliases/default",
        "org.freedesktop.DBus.Properties",
        "Get",
        g_variant_new("(ss)", "org.freedesktop.Secret.Collection", "Locked"),
        G_VARIANT_TYPE("(v)"),
        G_DBUS_CALL_FLAGS_NO_AUTO_START,
        150,
        NULL,
        &err
    );
    if (locked_res == NULL || err != NULL) {
        if (err != NULL) {
            g_error_free(err);
        }
        if (locked_res != NULL) {
            g_variant_unref(locked_res);
        }
        g_object_unref(bus);
        return 0;
    }

    GVariant *inner = NULL;
    g_variant_get(locked_res, "(v)", &inner);
    gboolean is_locked = TRUE;
    if (inner != NULL) {
        if (g_variant_is_of_type(inner, G_VARIANT_TYPE_BOOLEAN)) {
            is_locked = g_variant_get_boolean(inner);
        }
        g_variant_unref(inner);
    }
    g_variant_unref(locked_res);
    g_object_unref(bus);

    return is_locked ? 0 : 1;
}

int vh_libsecret_get(const char *key, char **out_val) {
    if (key == NULL || out_val == NULL) {
        return -1;
    }
    *out_val = NULL;
    if (!vh_libsecret_is_ready()) {
        return -1;
    }

    GError *err = NULL;
    gchar *pw = secret_password_lookup_sync(&VH_SECRET_SCHEMA, NULL, &err, "key", key, NULL);
    if (err != NULL) {
        g_error_free(err);
        if (pw != NULL) {
            secret_password_free(pw);
        }
        return -1;
    }
    if (pw == NULL) {
        return 0;
    }

    size_t len = strlen(pw);
    char *copy = (char *)malloc(len + 1);
    if (copy == NULL) {
        secret_password_free(pw);
        return -1;
    }
    memcpy(copy, pw, len + 1);
    secret_password_free(pw);
    *out_val = copy;
    return 1;
}

int vh_libsecret_set(const char *key, const char *label, const char *value) {
    if (key == NULL || label == NULL || value == NULL) {
        return -1;
    }
    if (!vh_libsecret_is_ready()) {
        return -1;
    }

    GError *err = NULL;
    gboolean ok = secret_password_store_sync(
        &VH_SECRET_SCHEMA,
        SECRET_COLLECTION_DEFAULT,
        label,
        value,
        NULL,
        &err,
        "key",
        key,
        NULL
    );
    if (err != NULL || !ok) {
        if (err != NULL) {
            g_error_free(err);
        }
        return -1;
    }
    return 0;
}

int vh_libsecret_delete(const char *key) {
    if (key == NULL) {
        return -1;
    }
    if (!vh_libsecret_is_ready()) {
        return -1;
    }

    GError *err = NULL;
    secret_password_clear_sync(&VH_SECRET_SCHEMA, NULL, &err, "key", key, NULL);
    if (err != NULL) {
        g_error_free(err);
        return -1;
    }
    return 0;
}

void vh_libsecret_free_str(char *ptr) {
    if (ptr != NULL) {
        free(ptr);
    }
}
