package org.fptn.vpn.utils.token;

import android.content.Context;
import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;

import androidx.lifecycle.MutableLiveData;

import org.fptn.vpn.R;
import org.fptn.vpn.database.AppDatabase;
import org.fptn.vpn.database.entity.ServerEntity;
import org.fptn.vpn.enums.ConnectionState;
import org.fptn.vpn.services.tile.FptnTileService;
import org.fptn.vpn.utils.SharedPrefUtils;

import java.security.KeyStore;
import java.util.Base64;
import java.util.List;
import java.util.HashSet;
import java.util.Objects;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

public final class KeySync {
    private static final String ALIAS = "pusya.keypage";
    private static final ScheduledExecutorService worker = Executors.newSingleThreadScheduledExecutor();
    private static final AtomicBoolean busy = new AtomicBoolean();
    public static final MutableLiveData<Integer> status = new MutableLiveData<>();
    public static final MutableLiveData<Long> changed = new MutableLiveData<>();
    private static volatile boolean deferred;

    private static SharedPreferences prefs(Context context) {
        return context.getSharedPreferences(ALIAS, Context.MODE_PRIVATE);
    }

    public static boolean linked(Context context) {
        return prefs(context).contains("secret");
    }

    public static void start(Context app) {
        worker.scheduleWithFixedDelay(() -> check(app, null), 0, 1, TimeUnit.HOURS);
        FptnTileService.getServiceStateMutableLiveData().observeForever(state -> {
            if (state == ConnectionState.DISCONNECTED && deferred) check(app, null);
        });
    }

    public static synchronized void unlink(Context context) {
        prefs(context).edit().clear().apply();
        deferred = false;
        status.postValue(R.string.sync_detached);
    }

    private static SecretKey deviceKey() throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        if (store.containsAlias(ALIAS)) return (SecretKey) store.getKey(ALIAS, null);
        KeyGenerator generator = KeyGenerator.getInstance("AES", "AndroidKeyStore");
        generator.init(new KeyGenParameterSpec.Builder(ALIAS,
                KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build());
        return generator.generateKey();
    }

    private static byte[] readSecret(SharedPreferences p) throws Exception {
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.DECRYPT_MODE, deviceKey(),
                new GCMParameterSpec(128, Base64.getDecoder().decode(p.getString("iv", ""))));
        return cipher.doFinal(Base64.getDecoder().decode(p.getString("secret", "")));
    }

    public static void check(Context context, String link) {
        Context app = context.getApplicationContext();
        if ((link == null && !linked(app)) || !busy.compareAndSet(false, true)) return;
        status.postValue(R.string.sync_busy);
        worker.execute(() -> {
            int result;
            try {
                result = refresh(app, link);
            } catch (Exception ignored) {
                result = R.string.sync_error;
            } finally {
                busy.set(false);
            }
            status.postValue(result);
        });
    }

    private static int refresh(Context app, String link) throws Exception {
        SharedPreferences p = prefs(app);
        String binding = p.getString("secret", null);
        AppDatabase db = AppDatabase.getInstance(app);
        List<ServerEntity> current = db.serverDAO().getServerList();
        if (current.isEmpty()) return R.string.sync_error;
        String username = current.get(0).getUsername();
        if (link == null && !username.equals(p.getString("account", ""))) return R.string.sync_error;
        byte[] key = link == null ? readSecret(p) : KeyPage.secret(link);
        boolean same = link == null || (binding != null && java.util.Arrays.equals(key, readSecret(p)));
        KeyPage page = KeyPage.open(key, KeyPage.fetch(key), username, same ? p.getLong("revision", 0) : 0);
        List<ServerEntity> servers = TokenUtils.parseToken(page.token);
        if (servers.isEmpty()) return R.string.sync_error;
        HashSet<Integer> retained = new HashSet<>();
        for (ServerEntity next : servers) {
            if (!username.equals(next.getUsername())) return R.string.sync_error;
            for (ServerEntity old : current) {
                if (old.getPort() == next.getPort() && Objects.equals(old.getHost(), next.getHost())
                        && old.isCensured() == next.isCensured() && Objects.equals(old.getName(), next.getName())
                        && retained.add(old.getId())) {
                    next.setId(old.getId());
                    next.setPingMs(old.getPingMs());
                    next.setSelected(old.isSelected());
                    break;
                }
            }
        }
        synchronized (KeySync.class) {
            if (!Objects.equals(binding, p.getString("secret", null))) return R.string.sync_detached;
            SharedPreferences.Editor editor = p.edit();
            if (link != null) {
                Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
                cipher.init(Cipher.ENCRYPT_MODE, deviceKey());
                editor.putString("iv", Base64.getEncoder().encodeToString(cipher.getIV()))
                        .putString("secret", Base64.getEncoder().encodeToString(cipher.doFinal(key)))
                        .putString("account", username);
            }
            boolean different = !servers.equals(current);
            if (!db.serverDAO().getServerList().equals(current)) return R.string.sync_error;
            deferred = different && FptnTileService.getServiceStateMutableLiveData().getValue() != ConnectionState.DISCONNECTED;
            if (different && !deferred) {
                SharedPreferences ui = app.getSharedPreferences("appearance", Context.MODE_PRIVATE);
                long requested = ui.getLong("next_server", Long.MIN_VALUE);
                db.runInTransaction(() -> {
                    if (!current.equals(db.serverDAO().getServerList())) throw new IllegalStateException();
                    db.serverDAO().deleteAndInsert(servers);
                });
                if (requested > 0 && !retained.contains((int) requested)) {
                    ui.edit().remove("next_server").apply();
                }
                SharedPrefUtils.saveTokenUpdatedDate(app, System.currentTimeMillis());
                changed.postValue(page.revision);
            }
            editor.putLong("revision", page.revision).apply();
            return deferred ? R.string.sync_deferred : different ? R.string.sync_updated : R.string.sync_current;
        }
    }
}
