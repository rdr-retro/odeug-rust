import java.util.ArrayList;
import java.util.List;

/**
 * Fixtures de referencia para el movimiento de `player.Player`.
 *
 * Copia literal de las ecuaciones de movimiento, colisión y estado de Player.java
 * (campos double, entradas float, AABB float) sobre un mundo controlable.
 * No depende de LWJGL ni de audio para poder ejecutarse sin ventana.
 */
public final class PlayerMovementFixture {
    private static final StringBuilder OUT = new StringBuilder();

    private interface World {
        int block(int x, int y, int z);
    }

    private static boolean isWater(int block) {
        return block >= 6 && block <= 15;
    }

    private static boolean isLava(int block) {
        return block >= 16 && block <= 25;
    }

    private static boolean isFluid(int block) {
        return isWater(block) || isLava(block);
    }

    private static boolean isPlant(int block) {
        return block == 39 || block == 40 || block == 41 || block == 42;
    }

    private static boolean isFire(int block) {
        return block == 51;
    }

    private static boolean solid(int block) {
        return block != 0 && !isFluid(block) && !isPlant(block) && !isFire(block);
    }

    private static float collisionHeight(int block) {
        return block == 34 ? 2.0f / 16.0f : 1.0f;
    }

    private static World flatWorld() {
        // Equivale a VoxelWorld::flat(3): chunks -3..3 cubren bloques -48..63.
        return (x, y, z) -> y >= 0 && y < 2 && x >= -48 && x < 64 && z >= -48 && z < 64 ? 1 : 0;
    }

    private static World obstacleWorld() {
        return (x, y, z) -> {
            int base = flatWorld().block(x, y, z);
            if (base != 0) {
                return base;
            }
            // Escalón de un bloque en el camino hacia -Z.
            if (x >= 7 && x <= 9 && z >= 3 && z <= 5 && y == 2) {
                return 3;
            }
            // Pared de dos bloques más adelante.
            if (x >= 6 && x <= 10 && z >= -1 && z <= 0 && (y == 2 || y == 3)) {
                return 3;
            }
            return 0;
        };
    }

    private static World waterWorld() {
        return (x, y, z) -> {
            if (x >= 5 && x <= 10 && z >= 3 && z <= 10 && y == 1) {
                return 6;
            }
            return flatWorld().block(x, y, z);
        };
    }

    private static World lavaWorld() {
        return (x, y, z) -> {
            if (x >= 5 && x <= 10 && z >= 3 && z <= 10 && y == 1) {
                return 16;
            }
            return flatWorld().block(x, y, z);
        };
    }

    private static World snowWorld() {
        return (x, y, z) -> {
            if (x == 8 && y == 2 && z == 8) {
                return 34;
            }
            return flatWorld().block(x, y, z);
        };
    }

    private static World ledgeWorld() {
        return (x, y, z) -> {
            // Hueco delante del jugador para probar la protección de agachado.
            if (x >= 4 && x <= 12 && z >= 0 && z <= 4 && y >= 0 && y < 2) {
                return 0;
            }
            return flatWorld().block(x, y, z);
        };
    }

    private static String bits(double value) {
        return Long.toUnsignedString(Double.doubleToLongBits(value));
    }

    private static void row(String scenario, int tick, RefPlayer player) {
        OUT.append("{\"scenario\":\"").append(scenario).append('"')
                .append(",\"tick\":").append(tick)
                .append(",\"x\":\"").append(bits(player.x)).append('"')
                .append(",\"y\":\"").append(bits(player.y)).append('"')
                .append(",\"z\":\"").append(bits(player.z)).append('"')
                .append(",\"xd\":\"").append(bits(player.xd)).append('"')
                .append(",\"yd\":\"").append(bits(player.yd)).append('"')
                .append(",\"zd\":\"").append(bits(player.zd)).append('"')
                .append(",\"onGround\":").append(player.onGround ? 1 : 0)
                .append("}\n");
    }

    public static void main(String[] args) {
        // Escenario plano: caída, caminar, saltar, agacharse, esprintar y lateral.
        run("flat", flatWorld(), 8.0, 3.0, 8.0, -90.0f, 0.0f, 420, tick -> {
            if (tick < 40) return new boolean[]{false, false, false, false, false, false, false};
            if (tick < 120) return new boolean[]{true, false, false, false, false, false, false};
            if (tick == 120) return new boolean[]{true, false, false, false, true, false, false};
            if (tick < 161) return new boolean[]{true, false, false, false, false, false, false};
            if (tick < 201) return new boolean[]{true, false, false, false, false, true, false};
            if (tick < 261) return new boolean[]{true, false, false, false, false, false, true};
            if (tick < 301) return new boolean[]{false, false, true, false, false, false, false};
            if (tick < 341) return new boolean[]{true, false, true, false, false, false, true};
            return new boolean[]{false, true, false, false, false, false, false};
        });

        // Escenario angulado: valida yaw+pitch, diagonal y salto.
        run("angled", flatWorld(), 4.0, 3.0, 20.0, 33.5f, 12.5f, 260, tick -> {
            if (tick < 20) return new boolean[]{false, false, false, false, false, false, false};
            if (tick < 100) return new boolean[]{true, false, false, true, false, false, false};
            if (tick == 100) return new boolean[]{true, false, false, true, true, false, false};
            if (tick < 150) return new boolean[]{true, false, false, true, false, false, true};
            if (tick < 200) return new boolean[]{true, false, false, true, false, false, false};
            return new boolean[]{false, false, true, false, false, false, false};
        });

        // Escenario con escalón y pared.
        run("obstacles", obstacleWorld(), 8.0, 3.0, 8.0, -90.0f, 0.0f, 220, tick -> {
            if (tick < 30) return new boolean[]{false, false, false, false, false, false, false};
            return new boolean[]{true, false, false, false, false, false, false};
        });

        // Agachado sobre el borde: el bucle de reducción evita caer al hueco.
        run("sneak", ledgeWorld(), 8.0, 3.0, 8.0, -90.0f, 0.0f, 180, tick -> {
            if (tick < 20) return new boolean[]{false, false, false, false, false, false, false};
            if (tick < 120) return new boolean[]{true, false, false, false, false, true, false};
            return new boolean[]{false, false, true, false, false, true, false};
        });

        // Vuelo: doble salto, ascenso, descenso, segundo doble salto y aterrizaje.
        run("flight", flatWorld(), 8.0, 3.0, 8.0, -90.0f, 0.0f, 180, tick -> {
            if (tick < 40) return new boolean[]{false, false, false, false, false, false, false};
            if (tick == 40) return new boolean[]{false, false, false, false, true, false, false};
            if (tick == 41) return new boolean[]{false, false, false, false, false, false, false};
            if (tick == 42) return new boolean[]{false, false, false, false, true, false, false};
            if (tick < 50) return new boolean[]{false, false, false, false, true, false, false};
            if (tick < 56) return new boolean[]{false, false, false, false, false, false, false};
            if (tick < 62) return new boolean[]{false, false, false, false, false, true, false};
            if (tick < 66) return new boolean[]{false, false, false, false, false, false, false};
            if (tick == 66) return new boolean[]{false, false, false, false, true, false, false};
            if (tick == 67) return new boolean[]{false, false, false, false, false, false, false};
            if (tick == 68) return new boolean[]{false, false, false, false, true, false, false};
            if (tick < 95) return new boolean[]{false, false, false, false, false, false, false};
            return new boolean[]{true, false, false, false, false, false, false};
        });

        // Agua: caída, flotación, ascenso, descenso y avance hasta el borde.
        run("water", waterWorld(), 8.0, 3.0, 8.0, -90.0f, 0.0f, 160, tick -> {
            if (tick < 20) return new boolean[]{false, false, false, false, false, false, false};
            if (tick < 40) return new boolean[]{false, false, false, false, true, false, false};
            if (tick < 60) return new boolean[]{false, false, false, false, false, false, false};
            if (tick < 140) return new boolean[]{true, false, false, false, false, false, false};
            return new boolean[]{false, false, false, false, false, false, false};
        });

        // Lava: mismas entradas que agua con otra aceleración, arrastre y gravedad.
        run("lava", lavaWorld(), 8.0, 3.0, 8.0, -90.0f, 0.0f, 160, tick -> {
            if (tick < 20) return new boolean[]{false, false, false, false, false, false, false};
            if (tick < 40) return new boolean[]{false, false, false, false, true, false, false};
            if (tick < 60) return new boolean[]{false, false, false, false, false, false, false};
            if (tick < 140) return new boolean[]{true, false, false, false, false, false, false};
            return new boolean[]{false, false, false, false, false, false, false};
        });

        // Salto esprintando en diagonal: usa getForwardVector y el impulso 0.2f.
        run("sprintjump", flatWorld(), 4.0, 3.0, 20.0, 33.5f, 12.5f, 180, tick -> {
            if (tick < 40) return new boolean[]{false, false, false, false, false, false, false};
            if (tick < 70) return new boolean[]{true, false, false, false, false, false, true};
            if (tick == 70) return new boolean[]{true, false, false, false, true, false, true};
            if (tick < 140) return new boolean[]{true, false, false, false, false, false, true};
            return new boolean[]{false, false, false, false, false, false, false};
        });

        // Capa de nieve: altura de colisión 0.125f.
        run("snow", snowWorld(), 8.0, 3.0, 8.0, -90.0f, 0.0f, 60, tick ->
                new boolean[]{false, false, false, false, false, false, false});

        System.out.print(OUT);
    }

    private interface InputScript {
        boolean[] at(int tick);
    }

    private static void run(String scenario, World world, double x, double y, double z,
                            float yaw, float pitch, int ticks, InputScript script) {
        RefPlayer player = new RefPlayer(world);
        player.x = x;
        player.y = y;
        player.z = z;
        player.xo = x;
        player.yo = y;
        player.zo = z;
        player.yaw = yaw;
        player.pitch = pitch;
        for (int tick = 1; tick <= ticks; tick++) {
            boolean[] keys = script.at(tick);
            player.tick(keys[0], keys[1], keys[2], keys[3], keys[4], keys[5], keys[6]);
            row(scenario, tick, player);
        }
    }

    private static final class RefPlayer {
        static final float PLAYER_WIDTH = 0.6f;
        static final float PLAYER_HEIGHT = 1.8f;
        static final float CROUCH_OFFSET = 0.2f;
        static final float STEP_HEIGHT = 0.61f;
        static final float GRAVITY = 0.08f;
        static final float DRAG = 0.98f;
        static final float SNEAK_SPEED_MODIFIER = 0.3f;
        static final float RUN_THRESHOLD = 0.8f;
        static final int INPUT_TRIGGER_WINDOW = 7;
        static final int SPRINT_DURATION = 20 * 30;

        final World world;
        double x, y, z;
        double xo, yo, zo;
        double xd, yd, zd;
        float yaw;
        float pitch;
        boolean onGround;
        boolean sneaking;
        boolean sprinting;
        boolean isCollidedHorizontally;
        int tickCount;
        int sprintTime;
        int sprintTriggerTime;
        int jumpTriggerTime;
        boolean sprintTriggerRegisteredReturn;
        boolean lastJumping;
        float lastForwardInput;
        boolean mayFly = true;
        boolean flying = false;
        float walkingSpeed = 0.2f;
        float flyingSpeed = 0.1f;
        float boostMultiplier = 1.0f;

        RefPlayer(World world) {
            this.world = world;
        }

        void tick(boolean w, boolean s, boolean a, boolean d,
                  boolean jump, boolean sneak, boolean ctrl) {
            tickCount++;
            xo = x;
            yo = y;
            zo = z;
            if (jumpTriggerTime > 0) jumpTriggerTime--;
            if (sprintTriggerTime > 0) sprintTriggerTime--;
            if (sprintTime > 0) {
                sprintTime--;
                if (sprintTime == 0) setSprinting(false);
            }

            float strafe = 0;
            float forward = 0;
            if (w) forward += 1;
            if (s) forward -= 1;
            if (a) strafe -= 1;
            if (d) strafe += 1;

            sneaking = sneak;
            updateSprintState(forward, ctrl);
            updateFlightToggle(jump);

            boolean inWater = checkInFluid(6);
            boolean inLava = checkInFluid(16);

            if (flying) {
                travelFlying(strafe, forward, jump, sneak);
            } else if (inWater) {
                if (jump) yd += 0.04f;
                travelInFluid(strafe, forward, 0.04f, 0.8f, 0.02f);
            } else if (inLava) {
                if (jump) yd += 0.04f;
                travelInFluid(strafe, forward, 0.02f, 0.5f, 0.02f);
            } else {
                if (jump && onGround) jumpFromGround();
                travelGrounded(strafe, forward);
            }

            lastJumping = jump;
            lastForwardInput = forward;
        }

        void setSprinting(boolean value) {
            sprinting = value;
            sprintTime = value ? SPRINT_DURATION : 0;
        }

        void updateSprintState(float forward, boolean sprintKey) {
            boolean enoughFood = mayFly;
            boolean wasRunning = lastForwardInput >= RUN_THRESHOLD;
            boolean forwardEnough = forward >= RUN_THRESHOLD;
            boolean backToZero = forward == 0.0f;
            boolean startForwardPress = !wasRunning && forwardEnough;

            if (onGround && !sprinting && enoughFood) {
                if (startForwardPress) {
                    if (sprintTriggerTime == 0) {
                        sprintTriggerTime = INPUT_TRIGGER_WINDOW;
                        sprintTriggerRegisteredReturn = false;
                    } else if (sprintTriggerRegisteredReturn) {
                        setSprinting(true);
                        sprintTriggerTime = 0;
                        sprintTriggerRegisteredReturn = false;
                    }
                } else if (sprintTriggerTime > 0 && backToZero) {
                    sprintTriggerRegisteredReturn = true;
                }
            }

            if (sneaking) {
                sprintTriggerTime = 0;
                sprintTriggerRegisteredReturn = false;
            }
            if (sprintKey && !sprinting && onGround && enoughFood && !sneaking) {
                setSprinting(true);
            }
            if (sprinting && (!forwardEnough || !enoughFood || sneaking)) {
                setSprinting(false);
            }
        }

        void updateFlightToggle(boolean jumping) {
            if (!mayFly) {
                flying = false;
                return;
            }
            if (!lastJumping && jumping) {
                if (jumpTriggerTime > 0) {
                    flying = !flying;
                    jumpTriggerTime = 0;
                } else {
                    jumpTriggerTime = 12;
                }
            }
            if (flying && sneaking) {
                sneaking = false;
            }
        }

        void travelGrounded(float strafe, float forward) {
            if (sneaking) {
                strafe *= SNEAK_SPEED_MODIFIER;
                forward *= SNEAK_SPEED_MODIFIER;
            }
            float slipperiness = 0.6f;
            float friction = onGround ? slipperiness * 0.91f : 0.91f;
            float accel;
            if (onGround) {
                float f3 = 0.16277136f / (friction * friction * friction);
                accel = walkingSpeed * (sprinting ? 1.3f : 1.0f) * f3;
            } else {
                accel = 0.02f;
            }

            moveRelative(strafe, forward, accel);
            move(xd, yd, zd);

            yd -= GRAVITY;
            yd *= DRAG;
            xd *= friction;
            zd *= friction;
        }

        void travelFlying(float strafe, float forward, boolean jumping, boolean sneakingInput) {
            float speed = flyingSpeed * (sprinting ? 2.5f : 1.5f);
            if (boostMultiplier > 0.0f) speed *= boostMultiplier;
            moveRelative(strafe, forward, speed);

            yd = 0.0;
            float vSpeed = 0.18f;
            if (boostMultiplier > 0.0f) vSpeed *= boostMultiplier;
            if (sneakingInput) yd -= vSpeed;
            if (jumping) yd += vSpeed;
            move(xd, yd, zd);
            xd *= 0.6;
            zd *= 0.6;
            yd = 0.0;
            onGround = true;
        }

        void travelInFluid(float strafe, float forward, float accel, float drag, float gravity) {
            if (sneaking) {
                strafe *= SNEAK_SPEED_MODIFIER;
                forward *= SNEAK_SPEED_MODIFIER;
            }

            moveRelative(strafe, forward, accel);
            move(xd, yd, zd);

            xd *= drag;
            yd *= drag;
            zd *= drag;
            yd -= gravity;

            if (isCollidedHorizontally
                    && isFree((float) xd, (float) (yd + 0.6f - y + y), (float) zd)) {
                yd = 0.3f;
            }
        }

        boolean checkInFluid(int fluidId) {
            AABB bb = new AABB(
                    (float) (x - PLAYER_WIDTH / 2.0f), (float) y, (float) (z - PLAYER_WIDTH / 2.0f),
                    (float) (x + PLAYER_WIDTH / 2.0f), (float) (y + PLAYER_HEIGHT),
                    (float) (z + PLAYER_WIDTH / 2.0f));
            int x0 = (int) Math.floor(bb.x0);
            int x1 = (int) Math.floor(bb.x1 + 1);
            int y0 = (int) Math.floor(bb.y0);
            int y1 = (int) Math.floor(bb.y1 + 1);
            int z0 = (int) Math.floor(bb.z0);
            int z1 = (int) Math.floor(bb.z1 + 1);

            for (int ix = x0; ix < x1; ix++) {
                for (int iy = y0; iy < y1; iy++) {
                    for (int iz = z0; iz < z1; iz++) {
                        if (world.block(ix, iy, iz) == fluidId) {
                            return true;
                        }
                    }
                }
            }
            return false;
        }

        boolean isFree(float xa, float ya, float za) {
            AABB bb = new AABB(
                    (float) (x - PLAYER_WIDTH / 2.0f), (float) y, (float) (z - PLAYER_WIDTH / 2.0f),
                    (float) (x + PLAYER_WIDTH / 2.0f), (float) (y + PLAYER_HEIGHT),
                    (float) (z + PLAYER_WIDTH / 2.0f)).move(xa, ya, za);
            return getCubes(bb).isEmpty();
        }

        void moveRelative(float strafe, float forward, float friction) {
            float f = strafe * strafe + forward * forward;
            if (f < 1.0E-4F) return;
            f = (float) Math.sqrt(f);
            if (f < 1.0F) f = 1.0F;
            f = friction / f;
            strafe *= f;
            forward *= f;

            float radYaw = (float) Math.toRadians(yaw + 90);
            float sinYaw = (float) Math.sin(radYaw);
            float cosYaw = (float) Math.cos(radYaw);

            xd += strafe * cosYaw + forward * sinYaw;
            zd += strafe * sinYaw - forward * cosYaw;
        }

        void jumpFromGround() {
            yd = 0.42f;
            if (sprinting) {
                float[] forward = getForwardVector();
                xd += forward[0] * 0.2f;
                zd += forward[2] * 0.2f;
            }
        }

        float[] getForwardVector() {
            float radYaw = (float) Math.toRadians(yaw + 90);
            float radPitch = (float) Math.toRadians(pitch);
            float cp = (float) Math.cos(radPitch);
            return new float[]{
                    (float) (Math.sin(radYaw) * cp),
                    -(float) Math.sin(radPitch),
                    -(float) (Math.cos(radYaw) * cp)
            };
        }

        void move(double xa, double ya, double za) {
            double xaOrg = xa;
            double yaOrg = ya;
            double zaOrg = za;
            float colH = sneaking ? PLAYER_HEIGHT - CROUCH_OFFSET : PLAYER_HEIGHT;
            AABB bb = new AABB(
                    (float) (x - PLAYER_WIDTH / 2.0f), (float) y, (float) (z - PLAYER_WIDTH / 2.0f),
                    (float) (x + PLAYER_WIDTH / 2.0f), (float) (y + colH),
                    (float) (z + PLAYER_WIDTH / 2.0f));

            if (sneaking && onGround) {
                float d = 0.05f;
                while (xa != 0.0 && getCubes(bb.cloneMove((float) xa, -1.0f, 0.0f)).isEmpty()) {
                    if (xa < d && xa >= -d) xa = 0;
                    else if (xa > 0) xa -= d;
                    else xa += d;
                }
                while (za != 0.0 && getCubes(bb.cloneMove(0.0f, -1.0f, (float) za)).isEmpty()) {
                    if (za < d && za >= -d) za = 0;
                    else if (za > 0) za -= d;
                    else za += d;
                }
                xaOrg = xa;
                zaOrg = za;
            }

            List<AABB> collisions = getCubes(bb.expand((float) xa, (float) ya, (float) za));
            for (AABB box : collisions) ya = box.clipYCollide(bb, (float) ya);
            bb.move(0, (float) ya, 0);

            double xaMove = xa;
            for (AABB box : collisions) xaMove = box.clipXCollide(bb, (float) xaMove);
            bb.move((float) xaMove, 0, 0);

            double zaMove = za;
            for (AABB box : collisions) zaMove = box.clipZCollide(bb, (float) zaMove);
            bb.move(0, 0, (float) zaMove);

            if (STEP_HEIGHT > 0 && onGround && (xaOrg != xaMove || zaOrg != zaMove)) {
                double xn = xaMove;
                double yn = ya;
                double zn = zaMove;
                xaMove = xaOrg;
                ya = (double) STEP_HEIGHT;
                zaMove = zaOrg;
                AABB sBox = new AABB(
                        (float) (x - PLAYER_WIDTH / 2.0f), (float) y, (float) (z - PLAYER_WIDTH / 2.0f),
                        (float) (x + PLAYER_WIDTH / 2.0f), (float) (y + colH),
                        (float) (z + PLAYER_WIDTH / 2.0f));
                List<AABB> sCol = getCubes(sBox.expand((float) xaMove, (float) ya, (float) zaMove));
                double yas = ya;
                for (AABB box : sCol) yas = box.clipYCollide(sBox, (float) yas);
                sBox.move(0, (float) yas, 0);
                double xas = xaMove;
                for (AABB box : sCol) xas = box.clipXCollide(sBox, (float) xas);
                sBox.move((float) xas, 0, 0);
                double zas = zaMove;
                for (AABB box : sCol) zas = box.clipZCollide(sBox, (float) zas);
                sBox.move(0, 0, (float) zas);
                yas = -(double) STEP_HEIGHT;
                for (AABB box : sCol) yas = box.clipYCollide(sBox, (float) yas);
                sBox.move(0, (float) yas, 0);
                if (xn * xn + zn * zn < xas * xas + zas * zas) {
                    xaMove = xas;
                    ya = yas;
                    zaMove = zas;
                    bb = sBox;
                } else {
                    xaMove = xn;
                    ya = yn;
                    zaMove = zn;
                }
            }

            x = (bb.x0 + bb.x1) / 2.0;
            y = bb.y0;
            z = (bb.z0 + bb.z1) / 2.0;

            isCollidedHorizontally = xaOrg != xaMove || zaOrg != zaMove;
            onGround = yaOrg != ya && yaOrg < 0.0;

            if (xaOrg != xaMove) xd = 0.0;
            if (yaOrg != ya) yd = 0.0;
            if (zaOrg != zaMove) zd = 0.0;
        }

        List<AABB> getCubes(AABB bb) {
            List<AABB> cubes = new ArrayList<>();
            int x0 = (int) Math.floor(bb.x0);
            int x1 = (int) Math.floor(bb.x1 + 1);
            int y0 = (int) Math.floor(bb.y0);
            int y1 = (int) Math.floor(bb.y1 + 1);
            int z0 = (int) Math.floor(bb.z0);
            int z1 = (int) Math.floor(bb.z1 + 1);
            for (int ix = x0; ix < x1; ix++) {
                for (int iy = y0; iy < y1; iy++) {
                    for (int iz = z0; iz < z1; iz++) {
                        int block = world.block(ix, iy, iz);
                        if (!solid(block)) {
                            continue;
                        }
                        cubes.add(new AABB(ix, iy, iz, ix + 1.0f,
                                iy + collisionHeight(block), iz + 1.0f));
                    }
                }
            }
            return cubes;
        }
    }

    private static final class AABB {
        public float x0, y0, z0, x1, y1, z1;

        AABB(float x0, float y0, float z0, float x1, float y1, float z1) {
            this.x0 = x0;
            this.y0 = y0;
            this.z0 = z0;
            this.x1 = x1;
            this.y1 = y1;
            this.z1 = z1;
        }

        AABB cloneMove(float xa, float ya, float za) {
            return new AABB(x0 + xa, y0 + ya, z0 + za, x1 + xa, y1 + ya, z1 + za);
        }

        AABB move(float xa, float ya, float za) {
            this.x0 += xa;
            this.y0 += ya;
            this.z0 += za;
            this.x1 += xa;
            this.y1 += ya;
            this.z1 += za;
            return this;
        }

        AABB expand(float xa, float ya, float za) {
            float _x0 = x0, _y0 = y0, _z0 = z0, _x1 = x1, _y1 = y1, _z1 = z1;
            if (xa < 0) _x0 += xa;
            if (xa > 0) _x1 += xa;
            if (ya < 0) _y0 += ya;
            if (ya > 0) _y1 += ya;
            if (za < 0) _z0 += za;
            if (za > 0) _z1 += za;
            return new AABB(_x0, _y0, _z0, _x1, _y1, _z1);
        }

        float clipXCollide(AABB bb, float xa) {
            if (bb.y1 <= y0 || bb.y0 >= y1 || bb.z1 <= z0 || bb.z0 >= z1) return xa;
            if (xa > 0 && bb.x1 <= x0) {
                float max = x0 - bb.x1;
                if (max < xa) xa = max;
            }
            if (xa < 0 && bb.x0 >= x1) {
                float max = x1 - bb.x0;
                if (max > xa) xa = max;
            }
            return xa;
        }

        float clipYCollide(AABB bb, float ya) {
            if (bb.x1 <= x0 || bb.x0 >= x1 || bb.z1 <= z0 || bb.z0 >= z1) return ya;
            if (ya > 0 && bb.y1 <= y0) {
                float max = y0 - bb.y1;
                if (max < ya) ya = max;
            }
            if (ya < 0 && bb.y0 >= y1) {
                float max = y1 - bb.y0;
                if (max > ya) ya = max;
            }
            return ya;
        }

        float clipZCollide(AABB bb, float za) {
            if (bb.x1 <= x0 || bb.x0 >= x1 || bb.y1 <= y0 || bb.y0 >= y1) return za;
            if (za > 0 && bb.z1 <= z0) {
                float max = z0 - bb.z1;
                if (max < za) za = max;
            }
            if (za < 0 && bb.z0 >= z1) {
                float max = z1 - bb.z0;
                if (max > za) za = max;
            }
            return za;
        }
    }
}
