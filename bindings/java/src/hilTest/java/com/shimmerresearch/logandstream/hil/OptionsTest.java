package com.shimmerresearch.logandstream.hil;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import org.junit.Test;

/** The Classic runner's arguments: no hardware. */
public class OptionsTest {

    @Test
    public void aPortAloneIsTheQuickRunThatWritesNothing() {
        Options o = Options.parse(new String[] { "COM7" });
        assertEquals("COM7", o.port);
        assertFalse(o.write);
        assertFalse(o.longRuns);
        assertEquals(1.0, o.accelToleranceMs2, 0);
    }

    @Test
    public void theOptInsAndTheToleranceInAnyOrder() {
        Options o = Options.parse(new String[] { "--long", "/dev/cu.Shimmer3R-86F8", "--accel-tolerance", "2.5",
                "--write" });
        assertEquals("/dev/cu.Shimmer3R-86F8", o.port);
        assertTrue(o.write);
        assertTrue(o.longRuns);
        assertEquals(2.5, o.accelToleranceMs2, 0);
    }

    @Test
    public void emptyArgumentsFromTheGradlePropertyAreIgnored() {
        assertEquals("COM7", Options.parse(new String[] { "", "COM7", " " }).port);
    }

    @Test
    public void whatItDoesNotTakeIsRefused() {
        refused(new String[] {}, "no port given");
        refused(new String[] { "COM7", "COM8" }, "one port only");
        refused(new String[] { "COM7", "--soak" }, "unknown option --soak");
        refused(new String[] { "COM7", "--accel-tolerance" }, "needs a value");
        refused(new String[] { "COM7", "--accel-tolerance", "x" }, "not a number");
        refused(new String[] { "COM7", "--accel-tolerance", "0" }, "must be above 0");
    }

    private static void refused(String[] args, String why) {
        try {
            Options.parse(args);
            fail("took " + String.join(" ", args));
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage(), e.getMessage().contains(why));
        }
    }
}
