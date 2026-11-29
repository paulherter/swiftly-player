package de.paulherter.swiftly.rustcore.host;

import static org.junit.Assert.assertNull;

import com.sun.jna.Structure;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.util.Map;
import java.util.concurrent.CyclicBarrier;
import java.util.concurrent.atomic.AtomicReference;
import org.junit.Test;

/**
 * u9-c1: the app must not die when several server answers arrive at once right after launch.
 *
 * Every answer of the host HTTP client goes back to the core as a `UniffiForeignFutureResultRustBuffer.UniffiByValue`.
 * Its `@Structure.FieldOrder` is (returnValue, callStatus), but ART hands the fields out as (callStatus, returnValue),
 * so JNA has to sort them on first use. JNA 5.17.0 sorts the ONE cached list in place and without a lock
 * (jna#1686, fixed in 5.18.1): two first uses at once leave the same field in it twice, and from then on every use
 * throws `Structure.getFieldOrder() ... which do not match declared field names`.
 *
 * HotSpot returns fields in source order, so `Probe` declares them in ART's order to give JNA the same input here.
 */
public class ForeignFutureStructRaceTest {
    @Structure.FieldOrder({"returnValue", "callStatus"})
    public static class Probe extends Structure {
        public long callStatus;
        public long returnValue;
    }

    private static final int ROUNDS = 2000;
    private static final int THREADS = 8;

    @Test
    public void manyAnswersAtOnceOnFirstUseDoNotCrash() throws Exception {
        AtomicReference<Throwable> crash = new AtomicReference<>();
        for (int round = 0; round < ROUNDS && crash.get() == null; round++) {
            forgetWhatJnaKnowsAboutStructures(); // every round is a fresh app launch
            CyclicBarrier start = new CyclicBarrier(THREADS);
            Thread[] answers = new Thread[THREADS];
            for (int i = 0; i < THREADS; i++) {
                answers[i] = new Thread(() -> {
                    try {
                        start.await();
                        new Probe().size();
                    } catch (Throwable t) {
                        crash.compareAndSet(null, t);
                    }
                });
                answers[i].start();
            }
            for (Thread t : answers) t.join();
        }
        assertNull("an answer crashed on first use of the result structure: " + crash.get(), crash.get());
    }

    /** Empties JNA's per-class caches (static maps on Structure), whatever they are called in this JNA version. */
    private static void forgetWhatJnaKnowsAboutStructures() throws Exception {
        for (Field f : Structure.class.getDeclaredFields()) {
            if (Modifier.isStatic(f.getModifiers()) && Map.class.isAssignableFrom(f.getType())) {
                f.setAccessible(true);
                ((Map<?, ?>) f.get(null)).clear();
            }
        }
    }
}
