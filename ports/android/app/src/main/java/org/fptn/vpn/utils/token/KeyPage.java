package org.fptn.vpn.utils.token;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.URI;
import java.net.URL;
import java.security.MessageDigest;
import java.time.Instant;
import java.util.Base64;
import java.util.Locale;
import javax.crypto.Cipher;
import javax.crypto.spec.GCMParameterSpec;
import javax.crypto.spec.SecretKeySpec;
import javax.net.ssl.HttpsURLConnection;

final class KeyPage {
    private static final String HOST = "velial6660.github.io";
    private static final int LIMIT = 512000;
    private static final ObjectMapper JSON = new ObjectMapper();

    final String token;
    final long revision;

    private KeyPage(String token, long revision) {
        this.token = token;
        this.revision = revision;
    }

    static byte[] secret(String link) {
        URI uri = URI.create(link.trim());
        String fragment = uri.getRawFragment();
        if (!"https".equalsIgnoreCase(uri.getScheme()) || !HOST.equalsIgnoreCase(uri.getHost())
                || uri.getRawUserInfo() != null || (uri.getPort() != -1 && uri.getPort() != 443)
                || !("/keys/".equals(uri.getRawPath()) || "/keys".equals(uri.getRawPath()))
                || fragment == null || !fragment.matches("[A-Za-z0-9_-]{43}")) {
            throw new IllegalArgumentException();
        }
        return Base64.getUrlDecoder().decode(fragment);
    }

    static String fileId(byte[] key) throws Exception {
        byte[] digest = MessageDigest.getInstance("SHA-256").digest(key);
        StringBuilder id = new StringBuilder();
        for (int i = 0; i < 12; i++) id.append(String.format(Locale.ROOT, "%02x", digest[i]));
        return id.toString();
    }

    static byte[] fetch(byte[] key) throws Exception {
        URL url = new URL("https://" + HOST + "/keys/d/" + fileId(key) + ".json");
        HttpsURLConnection http = (HttpsURLConnection) url.openConnection();
        http.setConnectTimeout(10000);
        http.setReadTimeout(10000);
        http.setUseCaches(false);
        http.setInstanceFollowRedirects(false);
        try {
            if (http.getResponseCode() != 200 || http.getContentLengthLong() > LIMIT) throw new IOException();
            try (InputStream input = http.getInputStream()) {
                ByteArrayOutputStream bytes = new ByteArrayOutputStream();
                byte[] buf = new byte[8192];
                int n;
                while ((n = input.read(buf)) != -1) {
                    if (bytes.size() + n > LIMIT) throw new IOException();
                    bytes.write(buf, 0, n);
                }
                return bytes.toByteArray();
            }
        } finally {
            http.disconnect();
        }
    }

    private static byte[] decode(JsonNode value) {
        return Base64.getDecoder().decode(value.asText().replace('-', '+').replace('_', '/'));
    }

    static KeyPage open(byte[] key, byte[] bytes, String username, long minimum) throws Exception {
        JsonNode file = JSON.readTree(bytes);
        long revision = Instant.parse(file.path("u").asText()).toEpochMilli();
        if (!file.path("v").isInt() || file.path("v").intValue() != 1 || revision <= 0 || revision < minimum)
            throw new IllegalArgumentException();
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.DECRYPT_MODE, new SecretKeySpec(key, "AES"),
                new GCMParameterSpec(128, decode(file.path("iv"))));
        JsonNode keys = JSON.readTree(cipher.doFinal(decode(file.path("ct")))).path("keys");
        if (!keys.isArray()) throw new IllegalArgumentException();
        for (JsonNode item : keys) {
            if (username.equals(item.path("name").textValue()) && item.path("token").isTextual()
                    && !item.path("label").asText().endsWith(" · прежний ключ")) {
                return new KeyPage(item.path("token").textValue(), revision);
            }
        }
        throw new IllegalArgumentException();
    }
}
