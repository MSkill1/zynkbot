package ai.containai.zynkbot

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * Android's own backup and its phone-to-phone transfer take nothing from the app
 * (KI-176, 2026-12-10). The manifest and the two rules files are read as they are in the
 * source tree, so a regenerated manifest that drops the lines fails here.
 */
class BackupOptOutTest {
    private fun source(path: String): String {
        val f = listOf(File("src/main/$path"), File("app/src/main/$path")).first { it.isFile }
        return f.readText()
    }
    private val domains = listOf("root", "file", "database", "sharedpref", "external")

    @Test fun theManifestSaysNoToBackup() {
        val m = source("AndroidManifest.xml")
        assertTrue(m.contains("android:allowBackup=\"false\""))
        assertTrue(m.contains("android:dataExtractionRules=\"@xml/data_extraction_rules\""))
        assertTrue(m.contains("android:fullBackupContent=\"@xml/backup_rules\""))
    }

    @Test fun nothingGoesToACloudBackupOrToANewPhone() {
        val rules = source("res/xml/data_extraction_rules.xml")
        val cloud = rules.substringAfter("<cloud-backup>").substringBefore("</cloud-backup>")
        val transfer = rules.substringAfter("<device-transfer>").substringBefore("</device-transfer>")
        for (part in listOf(cloud, transfer)) {
            for (d in domains) assertTrue("$d is left out", part.contains("<exclude domain=\"$d\" path=\".\" />"))
            assertTrue(!part.contains("<include"))
        }
    }

    @Test fun theOlderFormSaysTheSame() {
        val rules = source("res/xml/backup_rules.xml")
        assertEquals(domains.size, Regex("<exclude domain=").findAll(rules).count())
        for (d in domains) assertTrue(rules.contains("<exclude domain=\"$d\" path=\".\" />"))
    }
}
