import world.generation.procedural.ProceduralNoise;

/** Fixtures de referencia para ProceduralNoise. */
public final class NoiseFixture {
    private static final StringBuilder OUT = new StringBuilder();

    private static String bits(double value) {
        return Long.toUnsignedString(Double.doubleToLongBits(value));
    }

    private static void row(String kind, Object... values) {
        OUT.append("{\"kind\":\"").append(kind).append('"');
        for (int i = 0; i < values.length; i += 2) {
            OUT.append(",\"").append(values[i]).append("\":");
            Object value = values[i + 1];
            if (value instanceof String text) {
                OUT.append('"').append(text.replace("\\", "\\\\").replace("\"", "\\\"")).append('"');
            } else if (value instanceof Double number) {
                OUT.append(bits(number));
            } else {
                OUT.append(value);
            }
        }
        OUT.append("}\n");
    }

    public static void main(String[] args) {
        long[] seeds = {0L, 1L, -1L, 12345L, -987654321L, 9007199254740993L};
        String[] salts = {"", "a", "0:0", "123:-456", "x:y:z", "ñandú", "\uD83D\uDE00"};
        for (long seed : seeds) {
            for (String salt : salts) {
                row("mix", "seed", seed, "salt", salt, "value", ProceduralNoise.mixSeed(seed, salt));
            }
        }

        int[][] coords = {{0, 0}, {1, -1}, {123, 456}, {-100000, 100000}, {31, -33}};
        for (long seed : seeds) {
            for (int[] coord : coords) {
                row("white2d", "seed", seed, "x", coord[0], "z", coord[1],
                        "value", ProceduralNoise.white2D(seed, coord[0], coord[1]));
            }
        }

        double[][] points = {
                {0.0, 0.0}, {0.5, 0.5}, {-0.25, 3.75}, {123.125, -456.875},
                {-1000.0001, 2000.9999}, {31.5, -33.5},
        };
        for (long seed : seeds) {
            for (double[] point : points) {
                row("value2d", "seed", seed, "x", point[0], "z", point[1],
                        "value", ProceduralNoise.value2D(seed, point[0], point[1]));
                row("value3d", "seed", seed, "x", point[0], "y", point[0] * 0.5 + 4.0, "z", point[1],
                        "value", ProceduralNoise.value3D(seed, point[0], point[0] * 0.5 + 4.0, point[1]));
                row("fbm2d", "seed", seed, "x", point[0], "z", point[1], "octaves", 4,
                        "persistence", 0.5, "lacunarity", 2.0,
                        "value", ProceduralNoise.fbm2D(seed, point[0], point[1], 4, 0.5, 2.0));
                row("ridged2d", "seed", seed, "x", point[0], "z", point[1], "octaves", 3,
                        "value", ProceduralNoise.ridged2D(seed, point[0], point[1], 3));
            }
        }
        System.out.print(OUT);
    }
}
