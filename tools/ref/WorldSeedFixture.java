import java.io.BufferedWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;

/**
 * Genera valores de {@code Odeug.resolveWorldSeed} para cadenas fijas.
 *
 * El método Java es privado; este harness replica exactamente su cuerpo para
 * poder contrastar el port Rust sin modificar producción.
 */
public final class WorldSeedFixture {
    private static final String[] INPUTS = {
            "0",
            "-1",
            "+42",
            " 12345 ",
            "9223372036854775807",
            "9223372036854775808",
            "-9223372036854775808",
            "abc",
            "ñandú",
            "😀",
            "  hello world  ",
            "0x10",
            "Odeug",
            "semilla con espacios internos",
            "\u0001\u0002",
            "123abc"
    };

    private WorldSeedFixture() {
    }

    public static void main(String[] args) throws Exception {
        Path output = args.length > 0
                ? Paths.get(args[0])
                : Paths.get("tests/fixtures/world_seeds.jsonl");
        if (output.getParent() != null) {
            Files.createDirectories(output.getParent());
        }
        try (BufferedWriter writer = Files.newBufferedWriter(output, StandardCharsets.UTF_8)) {
            writer.write("{\"kind\":\"meta\",\"format\":\"odeug_world_seeds\",\"version\":1}\n");
            for (String input : INPUTS) {
                writer.write(String.format(
                        "{\"kind\":\"seed\",\"text\":\"%s\",\"seed\":%d}\n",
                        escape(input),
                        resolve(input)
                ));
            }
        }
    }

    private static long resolve(String text) {
        if (text == null || text.isBlank()) {
            throw new IllegalArgumentException("el fixture no incluye textos en blanco");
        }
        try {
            return Long.parseLong(text.trim());
        } catch (NumberFormatException ignored) {
            long hash = 0xcbf29ce484222325L;
            for (char c : text.trim().toCharArray()) {
                hash ^= c;
                hash *= 0x100000001b3L;
            }
            return hash;
        }
    }

    private static String escape(String text) {
        StringBuilder out = new StringBuilder(text.length());
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            switch (c) {
                case '\\' -> out.append("\\\\");
                case '"' -> out.append("\\\"");
                case '\n' -> out.append("\\n");
                case '\r' -> out.append("\\r");
                case '\t' -> out.append("\\t");
                default -> {
                    if (c < 0x20) {
                        out.append(String.format("\\u%04x", (int) c));
                    } else {
                        out.append(c);
                    }
                }
            }
        }
        return out.toString();
    }
}
