import world.generation.procedural.SurfaceRuleResolver;

/** Fixtures de referencia para SurfaceRuleResolver. */
public final class SurfaceFixture {
    private static final StringBuilder OUT = new StringBuilder();

    public static void main(String[] args) {
        SurfaceRuleResolver resolver = new SurfaceRuleResolver();
        String[] biomes = {
                "plains", "forest", "desert", "snowy_forest", "snowy_tundra",
                "windswept_hills", "frozen_ocean", "ocean", "unknown", "",
        };
        double[] slopes = {-1.0, 0.0, 2.349, 2.35, 3.2, 3.201, 3.5, 3.51, 6.0, 6.001, 12.0};
        double[] noises = {-0.5, -0.21, -0.2, -0.199, -0.001, 0.0, 0.001, 0.199, 0.2, 0.201, 0.21, 0.22, 0.221, 0.5};
        int row = 0;
        for (String biome : biomes) {
            for (int variant = 0; variant < 8; variant++) {
                for (double slope : slopes) {
                    for (double noise : noises) {
                        boolean land = (variant & 1) == 0;
                        boolean frozen = (variant & 2) != 0;
                        boolean volcanic = (variant & 4) != 0;
                        boolean sandy = variant == 2;
                        boolean gravel = variant == 4;
                        boolean clay = variant == 6;
                        SurfaceRuleResolver.ResolvedSurfaceColumn result = resolver.resolve(
                                new SurfaceRuleResolver.ColumnContext(
                                        biome, land, frozen, volcanic, sandy, gravel, clay,
                                        0.5, 0.5, slope, noise));
                        OUT.append("{\"kind\":\"row\",\"index\":").append(row++)
                                .append(",\"biome\":\"").append(biome).append('"')
                                .append(",\"variant\":").append(variant)
                                .append(",\"slope\":").append(Long.toUnsignedString(Double.doubleToLongBits(slope)))
                                .append(",\"noise\":").append(Long.toUnsignedString(Double.doubleToLongBits(noise)))
                                .append(",\"top\":").append(result.topBlock())
                                .append(",\"filler\":").append(result.fillerBlock())
                                .append(",\"deep\":").append(result.deepBlock())
                                .append(",\"depth\":").append(result.fillerDepth())
                                .append(",\"cover\":").append(result.coverBlock())
                                .append(",\"liquid\":").append(result.liquidBlock())
                                .append(",\"trees\":").append(result.allowTrees() ? 1 : 0)
                                .append(",\"structures\":").append(result.allowStructures() ? 1 : 0)
                                .append(",\"underwater\":").append(result.underwater() ? 1 : 0)
                                .append("}\n");
                    }
                }
            }
        }
        System.out.print(OUT);
    }
}
