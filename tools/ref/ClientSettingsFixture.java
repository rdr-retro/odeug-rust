import java.io.StringReader;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.Properties;

/**
 * Genera fixtures de `loadClientSettings` para las claves que comparte el port
 * Rust: `fovDegrees`, `showClouds` y `use3DClouds`.
 *
 * Reproduce exactamente las funciones privadas de `Odeug`: `Properties.load`,
 * `Float.parseFloat(value.trim())` con fallback y `Boolean.parseBoolean`.
 * Imprime JSON Lines y se ejecuta contra el JDK real.
 */
public final class ClientSettingsFixture {
    private static final StringBuilder OUT = new StringBuilder();

    public static void main(String[] args) {
        emit("", 75.0f, true, true);
        emit("fovDegrees=92.5", 75.0f, true, true);
        emit("fovDegrees= 80\nshowClouds=false\nuse3DClouds=true", 75.0f, true, true);
        emit("fovDegrees=80f\nshowClouds=TRUE\nuse3DClouds=False", 75.0f, true, true);
        emit("fovDegrees=0x1.4p6\nshowClouds=True\nuse3DClouds=yes", 75.0f, true, true);
        emit("fovDegrees=Infinity\nshowClouds=\nuse3DClouds=", 75.0f, true, true);
        emit("fovDegrees=-Infinity", 75.0f, true, true);
        emit("fovDegrees=NaN", 75.0f, true, true);
        emit("fovDegrees=not-a-number\nshowClouds=yes", 75.0f, true, true);
        emit("fovDegrees=\nshowClouds=true", 75.0f, true, true);
        emit("# comentario\n! otro comentario\nfovDegrees:70\nshowClouds true\nuse3DClouds:false", 75.0f, true, true);
        emit("fovDegrees  =  110.25  \nshowClouds = true\nuse3DClouds = false", 75.0f, true, true);
        emit("fovDegrees=75\nshowClouds=false\nuse3DClouds=false", 75.0f, true, true);
        emit("fovDegrees=75\nshowClouds\\=x=on\nuse3DClouds=true", 75.0f, true, true);
        emit("fovDegrees=80\\\n.5", 75.0f, true, true);
        emit("fovDegrees=\\u0038\\u0030\nshowClouds=\\u0074rue", 75.0f, true, true);
        emit("  fovDegrees\t=\t85\t\n  showClouds  true\n", 75.0f, true, true);
        emit("fovDegrees=-NaN", 75.0f, true, true);
        emit("fovDegrees=+NaN", 75.0f, true, true);
        emit("fovDegrees=+80", 75.0f, true, true);
        emit("fovDegrees=1.", 75.0f, true, true);
        emit("fovDegrees=.5", 75.0f, true, true);
        emit("fovDegrees=0X1.8P1", 75.0f, true, true);
        emit("fovDegrees=0x1.8p+1", 75.0f, true, true);
        emit("fovDegrees=0x.8p0", 75.0f, true, true);
        emit("fovDegrees=0x1.p0", 75.0f, true, true);
        emit("fovDegrees=0x1p-1", 75.0f, true, true);
        emit("fovDegrees=0x1p999", 75.0f, true, true);
        emit("fovDegrees=0x1p-999", 75.0f, true, true);
        emit("fovDegrees=0x1p", 75.0f, true, true);
        emit("fovDegrees=0x1p0d", 75.0f, true, true);
        emit("fovDegrees=80d", 75.0f, true, true);
        emit("fovDegrees=80F", 75.0f, true, true);
        emit("fovDegrees=80.", 75.0f, true, true);
        emit("fovDegrees=80 \nshowClouds=true \nuse3DClouds= true ", 75.0f, true, true);
        emit("fovDegrees=80\nemoji=\\uD83D\\uDE00\nshowClouds=true", 75.0f, true, true);
        emit("fovDegrees=80\nemoji=\uD83D\uDE00\nshowClouds=false", 75.0f, true, true);
        emit("fovDegrees=80\t\nshowClouds=\ttrue\t\nuse3DClouds=true\t", 75.0f, true, true);
        emit("fovDegrees=inf", 75.0f, true, true);
        emit("fovDegrees=infinity", 75.0f, true, true);
        emit("fovDegrees=nan", 75.0f, true, true);
        emit("fovDegrees=Inf", 75.0f, true, true);
        emit("fovDegrees=Infinityf", 75.0f, true, true);
        emit("fovDegrees=NaNf", 75.0f, true, true);
        emit("fovDegrees=1.e2", 75.0f, true, true);
        emit("fovDegrees=1e2.", 75.0f, true, true);
        emit("fovDegrees=1e", 75.0f, true, true);
        emit("fovDegrees=..5", 75.0f, true, true);
        emit("fovDegrees=0x.p0", 75.0f, true, true);
        emit("fovDegrees=0x1p0fD", 75.0f, true, true);
        emit("fovDegrees=\r\n80\r\nshowClouds=false\r\n", 75.0f, true, true);
        emit("fovDegrees=\r80\rshowClouds=false\ruse3DClouds=true", 75.0f, true, true);
        emit("fovDegrees=80\\\n  .5\nshowClouds=true", 75.0f, true, true);
        emit("fovDegrees=80\\\\\nshowClouds=false", 75.0f, true, true);
        System.out.print(OUT);
    }

    private static void emit(String text, float fallbackFov, boolean fallbackShowClouds, boolean fallbackUse3dClouds) {
        Properties properties = new Properties();
        try (StringReader reader = new StringReader(text)) {
            properties.load(reader);
        } catch (Exception exception) {
            throw new IllegalStateException(exception);
        }

        float fovDegrees = parseFloatSetting(properties, "fovDegrees", fallbackFov);
        boolean showClouds = Boolean.parseBoolean(
                properties.getProperty("showClouds", Boolean.toString(fallbackShowClouds)));
        boolean use3DClouds = Boolean.parseBoolean(
                properties.getProperty("use3DClouds", Boolean.toString(fallbackUse3dClouds)));

        OUT.append("{\"kind\":\"clientSettings\",\"text\":\"")
                .append(jsonEscape(text))
                .append("\",\"fallbackFovBits\":")
                .append(Float.floatToIntBits(fallbackFov))
                .append(",\"fovBits\":")
                .append(Float.floatToIntBits(fovDegrees))
                .append(",\"showClouds\":")
                .append(showClouds)
                .append(",\"use3DClouds\":")
                .append(use3DClouds)
                .append("}\n");
    }

    private static float parseFloatSetting(Properties properties, String key, float fallback) {
        String value = properties.getProperty(key);
        if (value == null || value.isBlank()) {
            return fallback;
        }
        try {
            return Float.parseFloat(value.trim());
        } catch (NumberFormatException exception) {
            return fallback;
        }
    }

    private static String jsonEscape(String value) {
        StringBuilder escaped = new StringBuilder(value.length() + 8);
        for (int index = 0; index < value.length(); index++) {
            char character = value.charAt(index);
            switch (character) {
                case '\\' -> escaped.append("\\\\");
                case '"' -> escaped.append("\\\"");
                case '\n' -> escaped.append("\\n");
                case '\r' -> escaped.append("\\r");
                case '\t' -> escaped.append("\\t");
                default -> escaped.append(character);
            }
        }
        return escaped.toString();
    }
}
