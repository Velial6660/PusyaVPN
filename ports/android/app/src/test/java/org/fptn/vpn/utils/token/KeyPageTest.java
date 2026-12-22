package org.fptn.vpn.utils.token;

import static org.junit.Assert.assertEquals;
import org.junit.Test;
import java.nio.charset.StandardCharsets;

public class KeyPageTest {
    private static final String LINK = "https://velial6660.github.io/keys/#BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc";
    private static final String FILE = """
            {"v":1,"u":"2026-01-01T00:00:00Z","iv":"AgICAgICAgICAgIC",
             "ct":"YZaCYiKYlx1BK6TZg--pWPAxHJ8DwgiY5GaSK3_9mUmgovPyR9j-JONmTjcUPzX5BKK01zAn0JbbeuxkSeRVzhHBtIrvJ2Pz2CcrlsbYrlpbgmD2MCYa_IqiQNlwR0fhSsgB3UixLf-6T13mZXBYgERKsKPdZfEsa3Z3gfGYNBYf793H"}
            """;

    @Test public void desktopFormat() throws Exception {
        byte[] key = KeyPage.secret(LINK);
        assertEquals("4bb06f8e4e3a7715d201d573", KeyPage.fileId(key));
        assertEquals("current", KeyPage.open(key, FILE.getBytes(StandardCharsets.UTF_8), "test", 0).token);
    }

    @Test(expected = IllegalArgumentException.class) public void rejectWrongOrigin() {
        KeyPage.secret(LINK.replace(".io/", ".io.example.org/"));
    }

    @Test(expected = IllegalArgumentException.class) public void rejectOldRevision() throws Exception {
        KeyPage.open(KeyPage.secret(LINK), FILE.getBytes(StandardCharsets.UTF_8), "test", Long.MAX_VALUE);
    }

    @Test(expected = IllegalArgumentException.class) public void rejectWrongAccount() throws Exception {
        KeyPage.open(KeyPage.secret(LINK), FILE.getBytes(StandardCharsets.UTF_8), "another", 0);
    }
}
