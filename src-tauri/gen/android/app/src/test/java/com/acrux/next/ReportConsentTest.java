package com.acrux.next;

import org.junit.Test;
import java.io.File;
import java.net.HttpURLConnection;
import java.net.URL;
import static org.junit.Assert.*;

public class ReportConsentTest {
    @Test public void reportsRequireAnActiveGrantAndCannotSurviveReenabling() throws Exception {
        assertFalse(BugReport.on);
        assertFalse(BugReport.manual());
        BugReport.start();
        assertNull(BugReport.sampler);

        File first = new File("1_first");
        File second = new File("2_second");
        HttpURLConnection connection = new HttpURLConnection(new URL("http://localhost")) {
            public void connect() { throw new AssertionError("Unexpected network connection"); }
            public void disconnect() {}
            public boolean usingProxy() { return false; }
        };
        try {
            assertFalse(BugReport.beginUpload(first, connection));
            BugReport.grant = "first";
            BugReport.on = true;
            assertTrue(BugReport.beginUpload(first, connection));
            assertFalse(BugReport.beginUpload(second, connection));

            BugReport.on = false;
            assertFalse(BugReport.permitted(first));
            BugReport.grant = "second";
            BugReport.on = true;
            assertFalse(BugReport.beginUpload(first, connection));
            assertTrue(BugReport.beginUpload(second, connection));
            assertFalse(BugReport.beginUpload(new File("untagged"), connection));
        } finally {
            BugReport.on = false;
            BugReport.grant = "";
            BugReport.sending = null;
        }
    }
}
