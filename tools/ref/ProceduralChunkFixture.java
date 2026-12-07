import java.io.BufferedWriter;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;

import world.Chunk;
import world.generation.ChunkGenerator;
import world.generation.procedural.OdeugProceduralChunkGenerator;
import world.generation.procedural.config.LegacyGenLayerConfig;

/**
 * Genera un fixture JSONL con los bloques exactos de varios chunks
 * procedurales y el punto de aparición calculado por Java.
 */
public final class ProceduralChunkFixture {
    private static final int[][] SEEDS = {
            {0, 12345},
            {0, -987654321},
            {1, 424242}
    };

    private ProceduralChunkFixture() {
    }

    public static void main(String[] args) throws IOException {
        Path output = args.length > 0
                ? Paths.get(args[0])
                : Paths.get("tests/fixtures/procedural_chunks.jsonl");
        if (output.getParent() != null) {
            Files.createDirectories(output.getParent());
        }
        try (BufferedWriter writer = Files.newBufferedWriter(output, StandardCharsets.UTF_8)) {
            writer.write("{\"kind\":\"meta\",\"format\":\"odeug_procedural_chunks\",\"version\":1}\n");
            for (int[] entry : SEEDS) {
                int configId = entry[0];
                long seed = entry[1];
                LegacyGenLayerConfig config = configFor(configId);
                OdeugProceduralChunkGenerator generator =
                        new OdeugProceduralChunkGenerator(seed, config);
                ChunkGenerator.SpawnPoint spawn = generator.suggestSpawnPoint();
                writer.write(String.format(
                        "{\"kind\":\"spawn\",\"config\":%d,\"seed\":%d,"
                                + "\"x\":%s,\"y\":%s,\"z\":%s}\n",
                        configId,
                        seed,
                        Float.toString(spawn.x()),
                        Float.toString(spawn.y()),
                        Float.toString(spawn.z())
                ));
                for (int cy = 0; cy <= 3; cy++) {
                    for (int cz = -1; cz <= 1; cz++) {
                        for (int cx = -1; cx <= 1; cx++) {
                            Chunk chunk = new Chunk(cx, cy, cz);
                            generator.generateChunk(chunk);
                            writer.write(String.format(
                                    "{\"kind\":\"chunk\",\"config\":%d,\"seed\":%d,"
                                            + "\"cx\":%d,\"cy\":%d,\"cz\":%d,\"blocks\":\"%s\"}\n",
                                    configId,
                                    seed,
                                    cx,
                                    cy,
                                    cz,
                                    hexBlocks(chunk)
                            ));
                        }
                    }
                }
            }
        }
    }

    private static LegacyGenLayerConfig configFor(int id) {
        if (id == 0) {
            return LegacyGenLayerConfig.defaults();
        }
        return new LegacyGenLayerConfig(
                LegacyGenLayerConfig.FORMAT,
                LegacyGenLayerConfig.CURRENT_VERSION,
                LegacyGenLayerConfig.GENERATOR_ID,
                "Costa organica",
                LegacyGenLayerConfig.DEFAULT_SEED_MODE,
                4827735523L,
                new LegacyGenLayerConfig.Designer(
                        0.66, 0.34, 0.06, 0.32, 0.24, 0.78, 0.22, 0.00,
                        0.52, 0.58, 0.80, 0.62, 0.92, 0.48, 0.34
                ),
                new LegacyGenLayerConfig.Pipeline(true, true, false),
                new LegacyGenLayerConfig.Metadata(
                        "Fixture", "2024-01-01T00:00:00Z", "2024-01-01T00:00:00Z", ""
                )
        );
    }

    private static String hexBlocks(Chunk chunk) {
        StringBuilder hex = new StringBuilder(Chunk.CHUNK_SIZE * Chunk.CHUNK_SIZE * Chunk.CHUNK_SIZE * 2);
        for (int z = 0; z < Chunk.CHUNK_SIZE; z++) {
            for (int y = 0; y < Chunk.CHUNK_SIZE; y++) {
                for (int x = 0; x < Chunk.CHUNK_SIZE; x++) {
                    byte block = chunk.getBlock(x, y, z);
                    hex.append(Character.forDigit((block >> 4) & 0xF, 16));
                    hex.append(Character.forDigit(block & 0xF, 16));
                }
            }
        }
        return hex.toString();
    }
}
