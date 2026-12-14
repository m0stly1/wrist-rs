import java.nio.file.Files;
import java.nio.file.Path;

// Independent reference for the normalized event stream, not Android platform code.
public final class TimerBench {
    static final class Timer {
        long depth, ms, completed, interrupted, unmatched;
        int since;

        void clear() {
            depth = ms = completed = interrupted = unmatched = since = 0;
        }

        void cut() {
            if (depth != 0) interrupted++;
            depth = 0;
        }

        void apply(int time, int op) {
            if (op == 1) {
                if (depth++ == 0) since = time;
            } else if (depth == 0) {
                unmatched++;
            } else if (--depth == 0) {
                ms += time - since;
                completed++;
            }
        }
    }

    static long replay(int[] events, Timer[] timers) {
        for (Timer t : timers) t.clear();
        for (int i = 0; i < events.length; i += 3) {
            int op = events[i + 2];
            if (op == 0) {
                for (Timer t : timers) t.cut();
            } else {
                timers[events[i + 1]].apply(events[i], op);
            }
        }
        long checksum = 0;
        for (Timer t : timers)
            checksum += t.ms + t.completed + t.interrupted + t.unmatched + t.depth;
        return checksum;
    }

    public static void main(String[] args) throws Exception {
        var lines = Files.readAllLines(Path.of(args[0]));
        int[] events = new int[lines.size() * 3];
        int size = 0, pos = 0;
        for (String line : lines) {
            String[] parts = line.split(" ");
            if (parts.length != 3) throw new IllegalArgumentException(line);
            for (String part : parts) events[pos++] = Integer.parseInt(part);
            size = Math.max(size, events[pos - 2] + 1);
        }
        Timer[] timers = new Timer[size];
        for (int i = 0; i < size; i++) timers[i] = new Timer();
        for (int round = 0; round < 31; round++) {
            long start = System.nanoTime(), checksum = 0;
            for (int i = 0; i < 500; i++) checksum += replay(events, timers);
            long ns = System.nanoTime() - start;
            if (round >= 10) System.err.println(ns / 500 + " " + checksum);
        }
        for (int i = 0; i < timers.length; i++) {
            Timer t = timers[i];
            System.out.printf("%d\t%d\t%d\t%d\t%d\t%d%n", i, t.ms, t.completed,
                              t.interrupted, t.unmatched, t.depth);
        }
    }
}
