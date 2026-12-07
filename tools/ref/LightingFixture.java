import java.util.HashMap;
import java.util.Map;
import java.util.Properties;
import lighting.IlluminationMode;
import lighting.IlluminationSettingsController;
import lighting.LegacySkyLightCurve;
import lighting.LightConstants;
import lighting.LightData;
import lighting.LightPropagation;
import lighting.LightingEngine;
import world.Chunk;

/** Fixtures de referencia para el port Rust de lighting. */
public final class LightingFixture {
    private static final StringBuilder OUT = new StringBuilder();

    public static void main(String[] args) throws Exception {
        emitConstants();
        emitLightData();
        emitSkyCurve();
        emitSettings();
        emitPropagation();
        System.out.print(OUT);
    }

    private static void emitConstants() {
        StringBuilder values = new StringBuilder();
        for (int id = 0; id < 256; id++) {
            byte block = (byte) id;
            if (id > 0) values.append(',');
            values.append('[').append(id)
                    .append(',').append(LightConstants.getLightOpacity(block))
                    .append(',').append(LightConstants.getLightEmission(block))
                    .append(',').append(LightConstants.usesNeighborBrightness(block) ? 1 : 0)
                    .append(',').append(LightConstants.isOpaqueForLight(block) ? 1 : 0)
                    .append(',').append(LightConstants.isAoOccluder(block) ? 1 : 0)
                    .append(',').append(LightConstants.isWater(block) ? 1 : 0)
                    .append(',').append(LightConstants.isLava(block) ? 1 : 0)
                    .append(',').append(LightConstants.isFluid(block) ? 1 : 0)
                    .append(',').append(LightConstants.isPlant(block) ? 1 : 0)
                    .append(',').append(LightConstants.isFire(block) ? 1 : 0)
                    .append(']');
        }
        emit("{\"kind\":\"constants\",\"values\":[" + values + "]}");
        StringBuilder clamps = new StringBuilder();
        for (int value = -20; value <= 30; value++) {
            if (clamps.length() > 0) clamps.append(',');
            clamps.append(LightConstants.clampLight(value));
        }
        emit("{\"kind\":\"clamp\",\"values\":[" + clamps + "]}");
    }

    private static void emitLightData() {
        StringBuilder pairs = new StringBuilder();
        int[] values = {-5, 0, 1, 7, 14, 15, 16, 31};
        for (int sky : values) {
            for (int block : values) {
                if (pairs.length() > 0) pairs.append(',');
                LightData data = LightData.of(sky, block);
                pairs.append('[').append(sky).append(',').append(block)
                        .append(',').append(data.skyLight())
                        .append(',').append(data.blockLight())
                        .append(',').append(LightData.packLightPair(sky, block) & 0xFF)
                        .append(']');
            }
        }
        emit("{\"kind\":\"lightData\",\"pairs\":[" + pairs + "]}");

        byte[] sky = {15, 8, 3, 0};
        byte[] block = {0, 4, 12, 15};
        byte[] packed = LightData.packChunkLighting(sky, block);
        emit("{\"kind\":\"packChunk\",\"packed\":[" + bytes(packed) + "]}");

        byte[] legacy = {15, 0, 8, 4, 3, 12, 0, 15};
        byte[] packedOut = new byte[4];
        byte[] skyOut = new byte[4];
        byte[] blockOut = new byte[4];
        LightData.unpackChunkLighting(legacy, packedOut);
        LightData.unpackChunkLighting(legacy, skyOut, blockOut);
        emit("{\"kind\":\"unpackLegacy\",\"packed\":[" + bytes(packedOut)
                + "],\"sky\":[" + bytes(skyOut) + "],\"block\":[" + bytes(blockOut) + "]}");

        emit("{\"kind\":\"emptyPayload\",\"length\":" + LightData.emptyChunkPayload().length + "}");

        // Errores esperados.
        emitError("mismatch", () -> LightData.packChunkLighting(new byte[2], new byte[3]));
        emitError("unpackSplitMismatch", () -> LightData.unpackChunkLighting(new byte[] {1, 2, 3}, new byte[2], new byte[3]));
        emitError("unpackBadLength", () -> LightData.unpackChunkLighting(new byte[5], new byte[3], new byte[3]));
        emitError("unpackPackedBadLength", () -> LightData.unpackChunkLighting(new byte[5], new byte[3]));
    }

    private interface ThrowingRunnable {
        void run();
    }

    private static void emitError(String name, ThrowingRunnable runnable) {
        try {
            runnable.run();
            emit("{\"kind\":\"error\",\"name\":\"" + name + "\",\"message\":null}");
        } catch (RuntimeException e) {
            emit("{\"kind\":\"error\",\"name\":\"" + name + "\",\"message\":\""
                    + e.getMessage().replace("\\", "\\\\").replace("\"", "\\\"") + "\"}");
        }
    }

    private static void emitSkyCurve() {
        float[] values = {Float.NaN, -1.0f, -0.0f, 0.0f, 0.1f, 0.25f, 0.5f, 0.75f, 0.9f, 1.0f, 1.5f};
        StringBuilder rows = new StringBuilder();
        for (float daylight : values) {
            for (float eclipse : values) {
                if (rows.length() > 0) rows.append(',');
                rows.append('[').append(Float.floatToIntBits(daylight)).append(',')
                        .append(Float.floatToIntBits(eclipse)).append(',')
                        .append(Float.floatToIntBits(LegacySkyLightCurve.getGlobalSkyLightValue(daylight, eclipse))).append(']');
            }
            if (rows.length() > 0) rows.append(',');
            rows.append('[').append(Float.floatToIntBits(daylight)).append(",0,0,0,")
                    .append(LegacySkyLightCurve.getGlobalSkyLightLevel(daylight)).append(']');
        }
        emit("{\"kind\":\"skyCurve\",\"rows\":[" + rows + "]}");

        float[] lights = {-5.0f, 0.0f, 2.0f, 4.0f, 7.5f, 15.0f, 20.0f};
        StringBuilder combos = new StringBuilder();
        for (float sky : lights) {
            for (float block : lights) {
                for (float global : lights) {
                    if (combos.length() > 0) combos.append(',');
                    combos.append('[').append(Float.floatToIntBits(sky)).append(',')
                            .append(Float.floatToIntBits(block)).append(',')
                            .append(Float.floatToIntBits(global)).append(',')
                            .append(Float.floatToIntBits(
                                    LegacySkyLightCurve.combineSkyAndBlockLight(sky, block, global))).append(']');
                }
            }
        }
        emit("{\"kind\":\"combine\",\"rows\":[" + combos + "]}");
    }

    private static void emitSettings() {
        String[] modes = {null, "", "  ", "normal", "NORMAL", " legacy ", "LEGACY", "other", "LeGaCy"};
        StringBuilder rows = new StringBuilder();
        for (String value : modes) {
            if (rows.length() > 0) rows.append(',');
            Properties properties = new Properties();
            if (value != null) {
                properties.setProperty("illumination", value);
            }
            IlluminationSettingsController controller = new IlluminationSettingsController();
            controller.load(properties);
            rows.append('[').append(value == null ? "null" : "\"" + value + "\"").append(',')
                    .append('"').append(controller.mode().name()).append('"').append(',')
                    .append('"').append(controller.buttonLabel()).append('"').append(']');
        }
        emit("{\"kind\":\"settings\",\"rows\":[" + rows + "]}");

        IlluminationSettingsController controller = new IlluminationSettingsController();
        emit("{\"kind\":\"settingsTransition\",\"initial\":\"" + controller.mode().name()
                + "\",\"setLegacy\":" + controller.setMode(IlluminationMode.LEGACY)
                + ",\"setLegacyAgain\":" + controller.setMode(IlluminationMode.LEGACY)
                + ",\"setNull\":" + controller.setMode(null)
                + ",\"cycle\":\"" + controller.cycleMode().name()
                + "\",\"label\":\"" + controller.buttonLabel() + "\"}");
    }

    private static void emitPropagation() {
        TestEngine engine = TestEngine.scenario();
        LightPropagation.propagateSkylight(engine, 2, 2, 2, 9, 9, 9);
        emit("{\"kind\":\"propagation\",\"stage\":\"sky\",\"sky\":[" + engine.skyDump()
                + "],\"block\":[" + engine.blockDump() + "]}");

        engine = TestEngine.scenario();
        LightPropagation.propagateBlockLight(engine, 2, 2, 2, 9, 9, 9);
        emit("{\"kind\":\"propagation\",\"stage\":\"block\",\"sky\":[" + engine.skyDump()
                + "],\"block\":[" + engine.blockDump() + "]}");

        engine = TestEngine.scenario();
        LightPropagation.propagateSkylight(engine, 2, 2, 2, 9, 9, 9);
        LightPropagation.propagateBlockLight(engine, 2, 2, 2, 9, 9, 9);
        emit("{\"kind\":\"propagation\",\"stage\":\"both\",\"sky\":[" + engine.skyDump()
                + "],\"block\":[" + engine.blockDump() + "]}");
    }

    private static String bytes(byte[] values) {
        StringBuilder builder = new StringBuilder();
        for (int i = 0; i < values.length; i++) {
            if (i > 0) builder.append(',');
            builder.append(values[i] & 0xFF);
        }
        return builder.toString();
    }

    private static void emit(String line) {
        OUT.append(line).append('\n');
    }

    /** Mundo de prueba con los mismos límites que usará Rust. */
    private static final class TestEngine implements LightingEngine {
        static final int SIZE = 12;
        final byte[] blocks = new byte[SIZE * SIZE * SIZE];
        final byte[] sky = new byte[SIZE * SIZE * SIZE];
        final byte[] block = new byte[SIZE * SIZE * SIZE];
        int fallbackSamples;

        static TestEngine scenario() {
            TestEngine engine = new TestEngine();
            for (int x = 0; x < SIZE; x++) {
                for (int y = 0; y < SIZE; y++) {
                    for (int z = 0; z < SIZE; z++) {
                        int id = 0;
                        if (y == 1) id = 1;
                        if (y == 2 && (x + z) % 3 == 0) id = 1;
                        if (x == 5 && y >= 3 && y <= 6) id = 6;
                        if (z == 7 && y >= 3 && y <= 5) id = 36;
                        if (x == 3 && z == 3) id = 16;
                        if (x == 9 && z == 9) id = 51;
                        if ((x == 0 || z == 0) && y == 4) id = 1;
                        engine.blocks[index(x, y, z)] = (byte) id;
                        if (y == 9) {
                            engine.sky[index(x, y, z)] = 15;
                        }
                    }
                }
            }
            engine.block[index(4, 5, 4)] = 12;
            engine.block[index(1, 5, 5)] = 10;
            return engine;
        }

        static int index(int x, int y, int z) {
            return x + y * SIZE + z * SIZE * SIZE;
        }

        String skyDump() {
            return dump(sky);
        }

        String blockDump() {
            return dump(block);
        }

        private static String dump(byte[] values) {
            StringBuilder builder = new StringBuilder();
            for (int i = 0; i < values.length; i++) {
                if (i > 0) builder.append(',');
                builder.append(values[i] & 0xFF);
            }
            return builder.toString();
        }

        @Override
        public IlluminationMode mode() {
            return IlluminationMode.NORMAL;
        }

        @Override public void initialize() {}
        @Override public void shutdown() {}
        @Override public void rebuildLighting(world.WorldManager world) {}
        @Override public void onChunkReady(Chunk chunk) {}
        @Override public void onBlockChanged(int worldX, int worldY, int worldZ) {}

        @Override
        public LightData sampleVertexLight(int blockX, int blockY, int blockZ, int face, float vx, float vy, float vz) {
            return LightData.DARK;
        }

        @Override
        public LightData samplePlantLight(int worldX, int worldY, int worldZ) {
            return LightData.DARK;
        }

        @Override
        public int getLightLevel(int x, int y, int z) {
            return Math.max(getSkyLight(x, y, z), getBlockLight(x, y, z));
        }

        @Override public boolean usesAmbientOcclusion() { return true; }

        @Override
        public byte getLoadedBlock(int x, int y, int z) {
            if (x < 0 || x >= SIZE || y < 0 || y >= SIZE || z < 0 || z >= SIZE) return -1;
            return blocks[index(x, y, z)];
        }

        @Override
        public int getSkyLight(int x, int y, int z) {
            if (x < 0 || x >= SIZE || y < 0 || y >= SIZE || z < 0 || z >= SIZE) return 0;
            return sky[index(x, y, z)] & 0xFF;
        }

        @Override
        public int getBlockLight(int x, int y, int z) {
            if (x < 0 || x >= SIZE || y < 0 || y >= SIZE || z < 0 || z >= SIZE) return 0;
            return block[index(x, y, z)] & 0xFF;
        }

        @Override
        public boolean setSkyLight(int x, int y, int z, int light) {
            if (x < 0 || x >= SIZE || y < 0 || y >= SIZE || z < 0 || z >= SIZE) return false;
            byte updated = (byte) (LightConstants.clampLight(light) & 0xFF);
            int i = index(x, y, z);
            if (sky[i] == updated) return false;
            sky[i] = updated;
            return true;
        }

        @Override
        public boolean setBlockLight(int x, int y, int z, int light) {
            if (x < 0 || x >= SIZE || y < 0 || y >= SIZE || z < 0 || z >= SIZE) return false;
            byte updated = (byte) (LightConstants.clampLight(light) & 0xFF);
            int i = index(x, y, z);
            if (block[i] == updated) return false;
            block[i] = updated;
            return true;
        }
    }
}
