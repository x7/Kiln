package kiln.agent;

import java.util.function.BiFunction;

public final class Hooks {
    public static volatile BiFunction<Object, Object[], Object> title;

    private Hooks() {
    }
}
