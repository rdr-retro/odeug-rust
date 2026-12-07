import java.util.LinkedHashMap;
import java.util.Map;
import java.util.SplittableRandom;
import time.CelestialCycle;
import time.EclipseController;
import time.TimeConfig;
import time.TimeConstants;
import time.TimeStateSnapshot;
import time.TimeSystem;

/**
 * Generador de fixtures de referencia para el port Rust del subsistema time.
 * Imprime JSON Lines; se ejecuta contra el bytecode Java original.
 */
public final class TimeFixture {
    private static final StringBuilder OUT = new StringBuilder();

    public static void main(String[] args) {
        emitRng();
        emitConfigs();
        emitCycles();
        emitEclipses();
        emitSystems();
        System.out.print(OUT);
    }

    private static void emitRng() {
        long[] seeds = {0L, 1L, 12_345L, -9L, Long.MIN_VALUE, Long.MAX_VALUE, 0x6a09e667f3bcc909L};
        for (long seed : seeds) {
            SplittableRandom rng = new SplittableRandom(seed);
            StringBuilder longs = new StringBuilder();
            StringBuilder doubles = new StringBuilder();
            for (int i = 0; i < 6; i++) {
                if (i > 0) longs.append(',');
                longs.append(rng.nextLong());
            }
            for (int i = 0; i < 6; i++) {
                if (i > 0) doubles.append(',');
                doubles.append(Double.doubleToLongBits(rng.nextDouble()));
            }
            emit("{\"kind\":\"rng\",\"seed\":" + seed
                    + ",\"longs\":[" + longs + "]"
                    + ",\"doubleBits\":[" + doubles + "]}");

            SplittableRandom ranges = new SplittableRandom(seed);
            StringBuilder rangeOut = new StringBuilder();
            long[][] longRanges = {{-10, 11}, {0, 1}, {0, 2}, {5, 6}, {-500, 501}, {0, 16}};
            for (long[] range : longRanges) {
                if (rangeOut.length() > 0) rangeOut.append(',');
                rangeOut.append(range[0]).append(',').append(range[1]).append(',')
                        .append(ranges.nextLong(range[0], range[1]));
            }
            for (int[] range : new int[][] {{-10, 11}, {0, 1}, {0, 2}, {7, 15}, {0, 16}}) {
                rangeOut.append(',').append(range[0]).append(',').append(range[1]).append(',')
                        .append(ranges.nextInt(range[0], range[1]));
            }
            emit("{\"kind\":\"rngRange\",\"seed\":" + seed + ",\"values\":[" + rangeOut + "]}");
        }
    }

    private static void emitConfigs() {
        emitConfig("defaults", TimeConfig.defaults(), null, null);

        emitConfig("clamped",
                new TimeConfig(0L, -20L, 99_999L, false, -3.5d, -100L, 9_999L, -7, -9, -50L, 99_999L),
                raw(0L, -20L, 99_999L, false, -3.5d, -100L, 9_999L, -7, -9, -50L, 99_999L),
                null);

        emitConfig("odd",
                new TimeConfig(101L, 10L, 20L, true, 0.25d, 17L, 3L, 2, 4, 55L, 7L),
                raw(101L, 10L, 20L, true, 0.25d, 17L, 3L, 2, 4, 55L, 7L),
                null);

        emitConfig("zeroDays",
                new TimeConfig(1L, 0L, 0L, true, 1.0d, 1L, 0L, 0, 0, 0L, 0L),
                raw(1L, 0L, 0L, true, 1.0d, 1L, 0L, 0, 0, 0L, 0L),
                null);

        Map<String, String> rules = new LinkedHashMap<>();
        rules.put(TimeConstants.RULE_TICKS_PER_DAY, "48000");
        rules.put(TimeConstants.RULE_SUNRISE_DURATION_TICKS, "2000");
        rules.put(TimeConstants.RULE_SUNSET_DURATION_TICKS, "1500");
        rules.put(TimeConstants.RULE_ECLIPSE_ENABLED, "TRUE");
        rules.put(TimeConstants.RULE_ECLIPSE_CHANCE, "0.1");
        rules.put(TimeConstants.RULE_ECLIPSE_DURATION_TICKS, "2000");
        rules.put(TimeConstants.RULE_ECLIPSE_FADE_TICKS, "250");
        rules.put(TimeConstants.RULE_ECLIPSE_MIN_COOLDOWN_DAYS, "3");
        rules.put(TimeConstants.RULE_ECLIPSE_MAX_COOLDOWN_DAYS, "6");
        rules.put(TimeConstants.RULE_ECLIPSE_CENTER_TICK, "10000");
        rules.put(TimeConstants.RULE_ECLIPSE_WINDOW_HALF_SPAN_TICKS, "1000");
        emitConfig("fromRules", TimeConfig.fromWorldRules(rules), null, rules);

        Map<String, String> badRules = new LinkedHashMap<>();
        badRules.put(TimeConstants.RULE_TICKS_PER_DAY, "nope");
        badRules.put(TimeConstants.RULE_SUNRISE_DURATION_TICKS, " 5");
        badRules.put(TimeConstants.RULE_ECLIPSE_ENABLED, "yes");
        badRules.put(TimeConstants.RULE_ECLIPSE_CHANCE, "NaN");
        badRules.put(TimeConstants.RULE_ECLIPSE_MIN_COOLDOWN_DAYS, "2147483648");
        emitConfig("badRules", TimeConfig.fromWorldRules(badRules), null, badRules);
        emitConfig("nullRules", TimeConfig.fromWorldRules(null), null, new LinkedHashMap<>());
    }

    private static String raw(long ticksPerDay, long sunrise, long sunset, boolean eclipseEnabled,
                              double chance, long eclipseDuration, long eclipseFade,
                              int minCooldown, int maxCooldown, long center, long halfSpan) {
        return "{\"ticksPerDay\":" + ticksPerDay
                + ",\"sunrise\":" + sunrise
                + ",\"sunset\":" + sunset
                + ",\"eclipseEnabled\":" + eclipseEnabled
                + ",\"chance\":" + chance
                + ",\"eclipseDuration\":" + eclipseDuration
                + ",\"eclipseFade\":" + eclipseFade
                + ",\"minCooldown\":" + minCooldown
                + ",\"maxCooldown\":" + maxCooldown
                + ",\"center\":" + center
                + ",\"halfSpan\":" + halfSpan + "}";
    }

    private static void emitConfig(String name, TimeConfig config, String raw, Map<String, String> inputRules) {
        StringBuilder rules = new StringBuilder();
        for (Map.Entry<String, String> entry : config.toWorldRules().entrySet()) {
            if (rules.length() > 0) rules.append(',');
            rules.append('"').append(entry.getKey()).append("\":\"")
                    .append(entry.getValue().replace("\\", "\\\\").replace("\"", "\\\""))
                    .append('"');
        }
        StringBuilder inputJson = new StringBuilder("null");
        if (inputRules != null) {
            inputJson.setLength(0);
            inputJson.append('{');
            boolean first = true;
            for (Map.Entry<String, String> entry : inputRules.entrySet()) {
                if (!first) inputJson.append(',');
                first = false;
                inputJson.append('"').append(entry.getKey()).append("\":\"")
                        .append(entry.getValue().replace("\\", "\\\\").replace("\"", "\\\""))
                        .append('"');
            }
            inputJson.append('}');
        }
        emit("{\"kind\":\"config\",\"name\":\"" + name + "\",\"config\":" + configJson(config)
                + ",\"raw\":" + (raw == null ? "null" : raw) + ",\"inputRules\":" + inputJson
                + ",\"rules\":{" + rules + "}}");
    }

    private static void emitCycles() {
        TimeConfig[] configs = {
                TimeConfig.defaults(),
                new TimeConfig(1L, 0L, 0L, true, 0.0d, 1L, 0L, 0, 0, 0L, 0L),
                new TimeConfig(101L, 10L, 20L, true, 0.25d, 17L, 3L, 2, 4, 55L, 7L),
                new TimeConfig(24_000L, 0L, 0L, true, 0.0d, 1L, 0L, 0, 0, 0L, 0L),
                new TimeConfig(24_000L, 12_000L, 12_000L, true, 0.0d, 1L, 0L, 0, 0, 0L, 0L)
        };
        long[] totals = {
                -24_001L, -24_000L, -1L, 0L, 1L, 250L, 500L, 999L, 1_000L, 5_999L,
                6_000L, 6_001L, 11_999L, 12_000L, 12_500L, 13_000L, 17_999L, 18_000L,
                23_000L, 23_999L, 24_000L, 24_001L, 48_000L, 123_456_789L,
                Long.MAX_VALUE, Long.MIN_VALUE
        };
        for (int ci = 0; ci < configs.length; ci++) {
            for (long total : totals) {
                emit("{\"kind\":\"cycle\",\"configIndex\":" + ci
                        + ",\"totalTicks\":" + total
                        + ",\"dayTime\":" + CelestialCycle.getDayTime(total, configs[ci].ticksPerDay())
                        + ",\"progressBits\":" + Float.floatToIntBits(
                        CelestialCycle.getDayProgress(total, configs[ci].ticksPerDay()))
                        + ",\"sunBits\":" + Float.floatToIntBits(
                        CelestialCycle.getSunAngleDegrees(total, configs[ci].ticksPerDay()))
                        + ",\"moonBits\":" + Float.floatToIntBits(
                        CelestialCycle.getMoonAngleDegrees(total, configs[ci].ticksPerDay()))
                        + ",\"daylightBits\":" + Float.floatToIntBits(
                        CelestialCycle.getDaylightStrength(total, configs[ci]))
                        + ",\"twilightBits\":" + Float.floatToIntBits(
                        CelestialCycle.getTwilightStrength(total, configs[ci]))
                        + ",\"isDay\":" + CelestialCycle.isDay(total, configs[ci])
                        + ",\"isNight\":" + CelestialCycle.isNight(total, configs[ci])
                        + "}");
            }
        }
    }

    private static void emitEclipses() {
        long[] seeds = {0L, 1L, 42L, -9L, 0x123456789abcdefL};
        TimeConfig[] configs = {
                TimeConfig.defaults(),
                new TimeConfig(2_400L, 100L, 200L, true, 1.0d, 400L, 50L, 0, 0, 1_200L, 100L),
                new TimeConfig(2_400L, 100L, 200L, true, 0.5d, 400L, 50L, 2, 5, 1_200L, 100L),
                new TimeConfig(2_400L, 100L, 200L, false, 1.0d, 400L, 50L, 0, 0, 1_200L, 100L),
                new TimeConfig(1L, 0L, 0L, true, 1.0d, 1L, 0L, 0, 0, 0L, 0L)
        };
        long[] sampleTicks = {0L, 1L, 500L, 1_000L, 2_399L, 2_400L, 7_200L, 14_400L, 24_000L};
        for (long seed : seeds) {
            for (int ci = 0; ci < configs.length; ci++) {
                for (long ticks : sampleTicks) {
                    EclipseController controller = new EclipseController(configs[ci], seed);
                    controller.synchronize(ticks);
                    emitEclipse(seed, ci, configs[ci], ticks, controller);
                    for (long extra : new long[] {0L, 1L, 100L, 450L}) {
                        long probe = ticks + extra;
                        emit("{\"kind\":\"eclipseProbe\",\"seed\":" + seed
                                + ",\"configIndex\":" + ci
                                + ",\"syncedTicks\":" + ticks
                                + ",\"probeTicks\":" + probe
                                + ",\"active\":" + controller.isEclipseActive(probe)
                                + ",\"strengthBits\":" + Float.floatToIntBits(
                                controller.getEclipseStrength(probe))
                                + "}");
                    }
                }
                // Avance día a día para ejercitar cooldown/rebuild.
                EclipseController controller = new EclipseController(configs[ci], seed);
                for (long day = 0; day <= 30; day++) {
                    long ticks = day * configs[ci].ticksPerDay() + (configs[ci].ticksPerDay() / 3L);
                    controller.synchronize(ticks);
                    emitEclipse(seed, ci, configs[ci], ticks, controller);
                }
                // Retroceder provoca rebuild.
                controller.synchronize(0L);
                emitEclipse(seed, ci, configs[ci], -100L, controller);
            }
        }

        // Snapshot/restore, incluido esquema incorrecto y nulos.
        EclipseController source = new EclipseController(TimeConfig.defaults(), 99L);
        source.synchronize(24_000L * 120L);
        TimeStateSnapshot snapshot = new TimeStateSnapshot(
                TimeStateSnapshot.SCHEMA_VERSION, 24_000L * 120L, false,
                source.getLastEvaluatedDay(), source.getScheduledEclipseStartTick(),
                source.getScheduledEclipseEndTick(), source.getCooldownDaysRemaining());
        for (int variant = 0; variant < 4; variant++) {
            EclipseController restored = new EclipseController(TimeConfig.defaults(), 99L);
            if (variant == 0) {
                restored.restore(snapshot);
            } else if (variant == 1) {
                restored.restore(null);
            } else if (variant == 2) {
                restored.restore(new TimeStateSnapshot(0, 0L, false, 5L, 6L, 7L, 8));
            } else {
                restored.restore(new TimeStateSnapshot(1, 0L, false, 5L, 6L, 7L, 8));
            }
            restored.synchronize(24_000L * 120L);
            emit("{\"kind\":\"eclipseRestore\",\"variant\":" + variant
                    + ",\"lastDay\":" + restored.getLastEvaluatedDay()
                    + ",\"start\":" + restored.getScheduledEclipseStartTick()
                    + ",\"end\":" + restored.getScheduledEclipseEndTick()
                    + ",\"cooldown\":" + restored.getCooldownDaysRemaining()
                    + ",\"strengthBits\":" + Float.floatToIntBits(
                    restored.getEclipseStrength(24_000L * 120L))
                    + "}");
        }
    }

    private static void emitEclipse(long seed, int configIndex, TimeConfig config, long ticks,
                                    EclipseController controller) {
        emit("{\"kind\":\"eclipse\",\"seed\":" + seed
                + ",\"configIndex\":" + configIndex
                + ",\"ticks\":" + ticks
                + ",\"lastDay\":" + controller.getLastEvaluatedDay()
                + ",\"start\":" + controller.getScheduledEclipseStartTick()
                + ",\"end\":" + controller.getScheduledEclipseEndTick()
                + ",\"cooldown\":" + controller.getCooldownDaysRemaining()
                + ",\"active\":" + controller.isEclipseActive(ticks)
                + ",\"strengthBits\":" + Float.floatToIntBits(controller.getEclipseStrength(ticks))
                + "}");
    }

    private static void emitSystems() {
        TimeSystem system = new TimeSystem(1234L);
        emitSystem("initial", system);
        system.advanceTicks(6_000L);
        emitSystem("advance6000", system);
        system.tick();
        emitSystem("tick", system);
        system.setPaused(true);
        system.tick();
        system.advanceTicks(500L);
        emitSystem("paused", system);
        system.setPaused(false);
        system.advanceTicks(23_999L);
        emitSystem("afterAdvance", system);
        TimeStateSnapshot snapshot = system.snapshot();
        emit("{\"kind\":\"systemSnapshot\",\"schema\":" + snapshot.schemaVersion()
                + ",\"total\":" + snapshot.totalTicks()
                + ",\"paused\":" + snapshot.paused()
                + ",\"lastDay\":" + snapshot.lastEvaluatedDay()
                + ",\"start\":" + snapshot.scheduledEclipseStartTick()
                + ",\"end\":" + snapshot.scheduledEclipseEndTick()
                + ",\"cooldown\":" + snapshot.cooldownDaysRemaining() + "}");
        system.reset();
        emitSystem("reset", system);
        system.setTime(24_000L * 50L);
        system.setPaused(true);
        system.loadSnapshot(snapshot);
        emitSystem("loadSnapshot", system);
        system.loadSnapshot(null);
        emitSystem("loadNull", system);
        system.loadSnapshot(new TimeStateSnapshot(0, 5L, true, 3L, 4L, 5L, 6));
        emitSystem("loadBadSchema", system);
    }

    private static void emitSystem(String name, TimeSystem system) {
        TimeStateSnapshot snapshot = system.snapshot();
        emit("{\"kind\":\"system\",\"name\":\"" + name + "\""
                + ",\"time\":" + system.getTime()
                + ",\"dayTime\":" + system.getDayTime()
                + ",\"dayIndex\":" + system.getDayIndex()
                + ",\"timeOfDayBits\":" + Float.floatToIntBits(system.getTimeOfDay())
                + ",\"sunBits\":" + Float.floatToIntBits(system.getSunAngle())
                + ",\"moonBits\":" + Float.floatToIntBits(system.getMoonAngle())
                + ",\"isDay\":" + system.isDay()
                + ",\"isNight\":" + system.isNight()
                + ",\"daylightBits\":" + Float.floatToIntBits(system.getDaylightStrength())
                + ",\"twilightBits\":" + Float.floatToIntBits(system.getTwilightStrength())
                + ",\"eclipseActive\":" + system.isEclipseActive()
                + ",\"eclipseStrengthBits\":" + Float.floatToIntBits(system.getEclipseStrength())
                + ",\"paused\":" + system.isPaused()
                + ",\"snapshot\":{\"schema\":" + snapshot.schemaVersion()
                + ",\"total\":" + snapshot.totalTicks()
                + ",\"paused\":" + snapshot.paused()
                + ",\"lastDay\":" + snapshot.lastEvaluatedDay()
                + ",\"start\":" + snapshot.scheduledEclipseStartTick()
                + ",\"end\":" + snapshot.scheduledEclipseEndTick()
                + ",\"cooldown\":" + snapshot.cooldownDaysRemaining() + "}}");
    }

    private static String configJson(TimeConfig config) {
        return "{\"ticksPerDay\":" + config.ticksPerDay()
                + ",\"sunrise\":" + config.sunriseDurationTicks()
                + ",\"sunset\":" + config.sunsetDurationTicks()
                + ",\"eclipseEnabled\":" + config.eclipseEnabled()
                + ",\"chanceBits\":" + Double.doubleToLongBits(config.eclipseChancePerEligibleDay())
                + ",\"eclipseDuration\":" + config.eclipseDurationTicks()
                + ",\"eclipseFade\":" + config.eclipseFadeTicks()
                + ",\"minCooldown\":" + config.eclipseMinCooldownDays()
                + ",\"maxCooldown\":" + config.eclipseMaxCooldownDays()
                + ",\"center\":" + config.eclipseCenterTick()
                + ",\"halfSpan\":" + config.eclipseWindowHalfSpanTicks()
                + ",\"midday\":" + config.middayTick()
                + ",\"sunsetStart\":" + config.sunsetStartTick() + "}";
    }

    private static void emit(String line) {
        OUT.append(line).append('\n');
    }
}
