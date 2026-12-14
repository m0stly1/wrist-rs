import java.nio.file.Files;
import java.nio.file.Paths;
import android.os.Debug;

public final class WatchBench {
    static native long replay(int field);
    static final int REPS = 50;

    public static void main(String[] args) throws Exception {
        System.load(args[0]);
        var rows = Files.readAllLines(Paths.get(args[1]));
        int[] events = new int[rows.size() * 3];
        int n = 0, pos = 0;
        for (String line : rows) {
            for (String part : line.split(" ")) events[pos++] = Integer.parseInt(part);
            n = Math.max(n, events[pos - 2] + 1);
        }
        TimerBench.Timer[] timers = new TimerBench.Timer[n];
        for (int i = 0; i < n; i++) timers[i] = new TimerBench.Timer();
        long expected = TimerBench.replay(events, timers);
        for (int i = 0; i < n; i++) {
            var t = timers[i];
            long[] fields = {t.ms, t.completed, t.interrupted, t.unmatched, t.depth};
            for (int j = 0; j < 5; j++)
                if (replay(5*i+j) != fields[j]) throw new AssertionError("Mismatch " + i);
        }
        System.out.println("matched " + n + " timers " + rows.size() + " records");
        for (int round = 0; round < 40; round++) {
            for (int slot = 0; slot < 2; slot++) {
                boolean rust = (round + slot) % 2 == 0;
                long sum = 0;
                long cpu = Debug.threadCpuTimeNanos();
                long wall = System.nanoTime();
                for (int j = 0; j < REPS; j++)
                    sum += rust ? replay(-1) : TimerBench.replay(events, timers);
                wall = System.nanoTime() - wall;
                cpu = Debug.threadCpuTimeNanos() - cpu;
                if (sum != REPS * expected || cpu <= 0) throw new AssertionError();
                if (round >= 20)
                    System.out.println((rust ? "Rust " : "ART ") + cpu/REPS + " " + wall/REPS);
            }
        }
    }
}
