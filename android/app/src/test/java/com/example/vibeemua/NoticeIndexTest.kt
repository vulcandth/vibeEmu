package com.example.vibeemua

import org.junit.Assert.*
import org.junit.Test

class NoticeIndexTest {
    @Test fun aLicenseCanBeFoundByPackageOrLicenseWithoutChangingItsContents() {
        val grant = "  This grant\n## is part of the notice\n- [not a package](https://example.com/)\n    indented"
        val text = "# Title\n\n## Rust dependencies\n\n### MIT License\n" +
            "- [editor 1.2](https://example.com/)\n- [renderer 1.3](https://example.com/)\n" +
            "```text\n$grant\n```\n<a id=\"BSD\"></a>\n### Other\nAnother grant"
        val notices = noticeIndex(text)
        assertEquals(2, notices.size)
        val mit = notices.single { it.matches("  RENDERER  mit ") }
        assertEquals("editor 1.2, renderer 1.3", mit.summary)
        assertTrue(mit.body.endsWith(grant))
        assertFalse(mit.matches("not a package"))
        assertTrue(notices.all { it.matches("") })
    }
}
