import java.util.Locale;
import world.generation.procedural.config.LegacyGenLayerConfig;
import world.generation.procedural.legacy.LegacyGenLayerSampler;

/** Fixtures de referencia para el sampler Legacy de generación. */
public final class LegacySamplerFixture {
    private static final StringBuilder OUT = new StringBuilder();

    private static final LegacyGenLayerConfig DEFAULT = LegacyGenLayerConfig.defaults();

    private static LegacyGenLayerConfig withDesigner(LegacyGenLayerConfig base, LegacyGenLayerConfig.Designer designer) {
        return new LegacyGenLayerConfig(
                base.format(), base.version(), base.generatorId(), base.presetName(), base.seedMode(),
                base.previewSeed(), designer, base.pipeline(), base.metadata());
    }

    private static LegacyGenLayerConfig withPipeline(LegacyGenLayerConfig base, LegacyGenLayerConfig.Pipeline pipeline) {
        return new LegacyGenLayerConfig(
                base.format(), base.version(), base.generatorId(), base.presetName(), base.seedMode(),
                base.previewSeed(), base.designer(), pipeline, base.metadata());
    }

    private static LegacyGenLayerConfig.Designer designerWith(
            LegacyGenLayerConfig.Designer d, double ocean, double biomeSize, double snow, double forests,
            double mountains, double caves, double sand, double rockiness, double volcanoes,
            double waterLevel, double naturality, double erosionStrength, double coastOrganic,
            double riverStrength, double microDetail) {
        return new LegacyGenLayerConfig.Designer(ocean, mountains, snow, forests, caves, sand, rockiness,
                volcanoes, biomeSize, waterLevel, naturality, erosionStrength, coastOrganic, riverStrength,
                microDetail);
    }

    private static String jsonString(String value) {
        return value == null ? "null" : "\"" + value.replace("\\", "\\\\").replace("\"", "\\\"") + "\"";
    }

    private static void emit(String line) {
        OUT.append(line).append('\n');
    }

    private static void emitRow(int configIndex, long seed, int x, int z) {
        LegacyGenLayerConfig config = configs()[configIndex];
        LegacyGenLayerSampler sampler = LegacyGenLayerSampler.forConfig(seed, config);
        LegacyGenLayerSampler.Sample sample = sampler.sample(x, z);
        double raw = sampler.rawHeight(x, z);
        emit("{\"kind\":\"row\",\"config\":" + configIndex + ",\"seed\":" + seed
                + ",\"x\":" + x + ",\"z\":" + z
                + ",\"raw\":" + Long.toUnsignedString(Double.doubleToLongBits(raw))
                + ",\"legacyBiomeId\":" + sample.legacyBiomeId()
                + ",\"biome\":" + jsonString(sample.biome())
                + ",\"land\":" + (sample.land() ? 1 : 0)
                + ",\"seaLevel\":" + bits(sample.seaLevel())
                + ",\"landSignal\":" + bits(sample.landSignal())
                + ",\"landDensity\":" + bits(sample.landDensity())
                + ",\"snowDensity\":" + bits(sample.snowDensity())
                + ",\"temperature\":" + bits(sample.temperature())
                + ",\"humidity\":" + bits(sample.humidity())
                + ",\"macroRelief\":" + bits(sample.macroRelief())
                + ",\"detailRelief\":" + bits(sample.detailRelief())
                + ",\"height\":" + bits(sample.height())
                + ",\"slope\":" + bits(sample.slope())
                + ",\"erosion\":" + bits(sample.erosion())
                + ",\"coastFactor\":" + bits(sample.coastFactor())
                + ",\"riverMask\":" + bits(sample.riverMask())
                + ",\"rockExposure\":" + bits(sample.rockExposure())
                + ",\"gravelExposure\":" + bits(sample.gravelExposure())
                + ",\"sandiness\":" + bits(sample.sandiness())
                + ",\"clayness\":" + bits(sample.clayness())
                + ",\"snowCoverage\":" + bits(sample.snowCoverage())
                + ",\"caveRichness\":" + bits(sample.caveRichness())
                + ",\"vegetationSuitability\":" + bits(sample.vegetationSuitability())
                + ",\"volcanicMask\":" + bits(sample.volcanicMask())
                + ",\"top\":" + jsonString(sample.topBlock())
                + ",\"under\":" + jsonString(sample.underBlock())
                + ",\"deep\":" + jsonString(sample.deepBlock())
                + ",\"cover\":" + jsonString(sample.coverBlock())
                + ",\"liquid\":" + jsonString(sample.liquid())
                + ",\"vegetation\":" + jsonString(sample.vegetation())
                + ",\"structure\":" + jsonString(sample.structure())
                + ",\"reason\":" + jsonString(sample.reason())
                + "}");
    }

    private static String bits(double value) {
        return Long.toUnsignedString(Double.doubleToLongBits(value));
    }

    private static LegacyGenLayerConfig[] configs;

    private static LegacyGenLayerConfig[] configs() {
        if (configs != null) {
            return configs;
        }
        LegacyGenLayerConfig.Designer d = DEFAULT.designer();
        LegacyGenLayerConfig.Designer customDesigner = new LegacyGenLayerConfig.Designer(
                0.66, 0.34, 0.06, 0.32, 0.24, 0.78, 0.22, 0.00, 0.52, 0.58, 0.80, 0.62, 0.92, 0.48, 0.34);
        LegacyGenLayerConfig custom = new LegacyGenLayerConfig(
                LegacyGenLayerConfig.FORMAT, LegacyGenLayerConfig.CURRENT_VERSION,
                LegacyGenLayerConfig.GENERATOR_ID, "Costa organica", LegacyGenLayerConfig.DEFAULT_SEED_MODE,
                4827735523L, customDesigner, new LegacyGenLayerConfig.Pipeline(true, true, false),
                LegacyGenLayerConfig.Metadata.defaults());

        configs = new LegacyGenLayerConfig[] {
                DEFAULT.withPreviewSeed(12345L),
                custom,
                withDesigner(DEFAULT, designerWith(d, 0.20, d.biomeSize(), d.snow(), d.forests(), d.mountains(),
                        d.caves(), d.sand(), d.rockiness(), d.volcanoes(), d.waterLevel(), d.naturality(),
                        d.erosionStrength(), d.coastOrganic(), d.riverStrength(), d.microDetail())),
                withDesigner(DEFAULT, designerWith(d, d.ocean(), 0.15, d.snow(), d.forests(), d.mountains(),
                        d.caves(), d.sand(), d.rockiness(), d.volcanoes(), d.waterLevel(), d.naturality(),
                        d.erosionStrength(), d.coastOrganic(), d.riverStrength(), d.microDetail())),
                withPipeline(DEFAULT, new LegacyGenLayerConfig.Pipeline(false, false, false)),
                withPipeline(DEFAULT, new LegacyGenLayerConfig.Pipeline(true, false, true)),
                withDesigner(DEFAULT, designerWith(d, 0.90, 0.90, 0.90, 0.90, 0.90, 0.90, 0.90, 0.90, 0.90,
                        0.90, 0.90, 0.90, 0.90, 0.90, 0.90)),
        };
        return configs;
    }

    public static void main(String[] args) {
        long[] seeds = {12345L, 0L, -987654321L, 42L, 9007199254740993L};
        int[][] coords = {
                {128, -96}, {0, 0}, {-1, -1}, {15, 15}, {31, -33},
                {1000, -2000}, {-512, 768}, {7, 7}, {-100000, 100000},
        };
        for (int config = 0; config < configs().length; config++) {
            for (long seed : seeds) {
                for (int[] coord : coords) {
                    emitRow(config, seed, coord[0], coord[1]);
                }
            }
        }
        System.out.print(OUT);
    }
}
