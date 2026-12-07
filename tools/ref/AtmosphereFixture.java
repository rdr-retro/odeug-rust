import org.joml.Vector3f;
import time.TimeConfig;
import time.TimeSystem;

/**
 * Genera fixtures para el port Rust de AtmosphereManager y de las partes puras
 * de LightingManager.
 *
 * El fixture usa el codigo Java original para calcular los colores y serializa
 * los bits IEEE-754 de cada float. Asi la prueba Rust puede exigir igualdad
 * exacta, no solo una aproximacion visual.
 */
public final class AtmosphereFixture {
    private static final StringBuilder OUT = new StringBuilder();

    private static final long[] DEFAULT_TIMES = {
            0L, 250L, 500L, 750L, 1_000L, 6_000L, 11_500L, 12_000L,
            12_250L, 12_500L, 13_000L, 18_000L, 23_999L, -1L, 30_000L
    };

    private static final long[] ECLIPSE_TIMES = {
            0L, 5_000L, 5_550L, 6_000L, 6_450L, 7_000L, 24_000L
    };

    public static void main(String[] args) {
        AtmosphereManager atmosphere = new AtmosphereManager();
        LightingManager lighting = new LightingManager();
        emitSeries(atmosphere, lighting, "default", TimeConfig.defaults(), 42L, DEFAULT_TIMES);
        emitSeries(atmosphere, lighting, "eclipse", eclipseConfig(), 42L, ECLIPSE_TIMES);
        emitVanillaSamples(atmosphere);
        emitLighting(lighting, "default", TimeConfig.defaults(), 42L, DEFAULT_TIMES);
        emitLighting(lighting, "eclipse", eclipseConfig(), 42L, ECLIPSE_TIMES);
        System.out.print(OUT);
    }

    private static TimeConfig eclipseConfig() {
        return new TimeConfig(
                24_000L,
                1_000L,
                1_000L,
                true,
                1.0d,
                900L,
                120L,
                0,
                0,
                6_000L,
                500L
        );
    }

    private static void emitSeries(
            AtmosphereManager atmosphere,
            LightingManager lighting,
            String name,
            TimeConfig config,
            long seed,
            long[] times
    ) {
        for (long time : times) {
            TimeSystem timeSystem = new TimeSystem(seed, config);
            timeSystem.setTime(time);

            emit("{"
                    + "\"kind\":\"atmosphere\","
                    + "\"name\":\"" + name + "@" + time + "\","
                    + "\"time\":" + time + ","
                    + "\"daylightBits\":" + bits(timeSystem.getDaylightStrength()) + ","
                    + "\"twilightBits\":" + bits(timeSystem.getTwilightStrength()) + ","
                    + "\"eclipseBits\":" + bits(timeSystem.getEclipseStrength()) + ","
                    + "\"sky\":" + bits(atmosphere.getCurrentSkyColor(timeSystem)) + ","
                    + "\"zenith\":" + bits(atmosphere.getCurrentSkyZenithColor(timeSystem)) + ","
                    + "\"mid\":" + bits(atmosphere.getCurrentSkyMidColor(timeSystem)) + ","
                    + "\"horizon\":" + bits(atmosphere.getCurrentSkyHorizonColor(timeSystem)) + ","
                    + "\"fog\":" + bits(atmosphere.getCurrentFogColor(timeSystem)) + ","
                    + "\"cloud\":" + bits(atmosphere.getCurrentCloudColor(timeSystem)) + ","
                    + "\"skyLight\":" + bits(lighting.getCurrentSkyLightColor(timeSystem)) + ","
                    + "\"skyLightStrengthBits\":" + bits(lighting.getCurrentSkyLightStrength(timeSystem)) + ","
                    + "\"rainBits\":" + bits(atmosphere.getCurrentRainStrength())
                    + "}");
        }
    }

    private static void emitVanillaSamples(AtmosphereManager atmosphere) {
        TimeSystem day = new TimeSystem(42L, TimeConfig.defaults());
        day.setTime(6_000L);
        TimeSystem sunset = new TimeSystem(42L, TimeConfig.defaults());
        sunset.setTime(12_500L);
        TimeSystem night = new TimeSystem(42L, TimeConfig.defaults());
        night.setTime(18_000L);

        Vector3f sunUp = new Vector3f(0.0f, 1.0f, 0.0f);
        Vector3f sunSetting = new Vector3f(0.0f, 0.05f, -1.0f).normalize();
        Vector3f sunDown = new Vector3f(0.0f, -1.0f, 0.0f);

        emitVanilla(atmosphere, "day-up", day, new Vector3f(0.0f, 1.0f, 0.0f), sunUp);
        emitVanilla(atmosphere, "day-horizon", day, new Vector3f(1.0f, 0.0f, 0.0f), sunUp);
        emitVanilla(atmosphere, "day-sun", day, new Vector3f(0.0f, 0.5f, -0.8660254f), sunUp);
        emitVanilla(atmosphere, "sunset-up", sunset, new Vector3f(0.0f, 1.0f, 0.0f), sunSetting);
        emitVanilla(atmosphere, "sunset-horizon", sunset, new Vector3f(0.0f, 0.0f, -1.0f), sunSetting);
        emitVanilla(atmosphere, "night-up", night, new Vector3f(0.0f, 1.0f, 0.0f), sunDown);
        emitVanilla(atmosphere, "night-down", night, new Vector3f(0.0f, -1.0f, 0.0f), sunDown);
    }

    private static void emitVanilla(
            AtmosphereManager atmosphere,
            String name,
            TimeSystem timeSystem,
            Vector3f view,
            Vector3f sun
    ) {
        emit("{"
                + "\"kind\":\"vanilla\","
                + "\"name\":\"" + name + "\","
                + "\"time\":" + timeSystem.getTime() + ","
                + "\"view\":" + bits(view.x, view.y, view.z) + ","
                + "\"sun\":" + bits(sun.x, sun.y, sun.z) + ","
                + "\"color\":" + bits(atmosphere.sampleVanillaSkyColor(timeSystem, view, sun))
                + "}");
    }

    private static void emitLighting(
            LightingManager lighting,
            String series,
            TimeConfig config,
            long seed,
            long[] times
    ) {
        for (long time : times) {
            TimeSystem timeSystem = new TimeSystem(seed, config);
            timeSystem.setTime(time);
            emit("{"
                    + "\"kind\":\"lighting\","
                    + "\"series\":\"" + series + "\","
                    + "\"name\":\"" + series + "@" + time + "\","
                    + "\"time\":" + time + ","
                    + "\"legacyBits\":" + bits(lighting.getLegacyGlobalSkyLightValue(timeSystem)) + ","
                    + "\"safeBits\":" + bits(lighting.getSafeGlobalSkyLightUniform(timeSystem)) + ","
                    + "\"ambientFloorBits\":" + bits(lighting.getCurrentAmbientFloor()) + ","
                    + "\"strengthBits\":" + bits(lighting.getCurrentSkyLightStrength(timeSystem))
                    + "}");
        }
    }

    private static String bits(float... values) {
        StringBuilder out = new StringBuilder("[");
        for (int index = 0; index < values.length; index++) {
            if (index > 0) {
                out.append(',');
            }
            out.append(Float.floatToIntBits(values[index]));
        }
        return out.append(']').toString();
    }

    private static long bits(float value) {
        return Float.floatToIntBits(value);
    }

    private static void emit(String line) {
        OUT.append(line).append('\n');
    }
}
