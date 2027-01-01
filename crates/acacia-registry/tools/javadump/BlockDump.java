// Dumps Java 26.x blocks and items for gen.mjs: per block its properties (as the static field that declares
// each, so same-named properties with different values stay apart), default state and first state id; per item
// the block it places; the blocks whose shape shifts with their position; per state its collision and outline boxes
// with an empty context, unshifted.
// Run: see ../../README.md "Data sources".
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.IdentityHashMap;
import java.util.Map;

import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.util.StringRepresentable;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.Item;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.Property;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.phys.shapes.CollisionContext;
import net.minecraft.world.phys.shapes.VoxelShape;

public class BlockDump {
    static final Map<Property<?>, String> CONSTANTS = new IdentityHashMap<>();

    static void collect(Class<?> c) throws Exception {
        for (Field f : c.getDeclaredFields()) {
            if (!Modifier.isStatic(f.getModifiers()) || !Property.class.isAssignableFrom(f.getType())) continue;
            f.setAccessible(true);
            Property<?> p = (Property<?>) f.get(null);
            String owner = c.getSimpleName().equals("BlockStateProperties") ? "" : c.getSimpleName() + ".";
            CONSTANTS.putIfAbsent(p, owner + f.getName());
        }
    }

    static String json(String s) {
        return "\"" + s.replace("\\", "\\\\").replace("\"", "\\\"") + "\"";
    }

    static String value(Object v) {
        return v instanceof StringRepresentable r ? r.getSerializedName() : String.valueOf(v);
    }

    interface Shape {
        VoxelShape of(BlockState state, BlockGetter level, BlockPos pos, CollisionContext context);
    }

    /** One list of boxes per state, without the block's position-dependent offset. */
    static void shapes(StringBuilder out, String key, Shape shape) {
        out.append(",").append(json(key)).append(":[");
        for (int id = 0; id < Block.BLOCK_STATE_REGISTRY.size(); id++) {
            BlockState s = Block.BLOCK_STATE_REGISTRY.byId(id);
            if (id > 0) out.append(",");
            out.append("[");
            boolean firstBox = true;
            VoxelShape at = shape.of(s, EmptyBlockGetter.INSTANCE, BlockPos.ZERO, CollisionContext.empty());
            boolean shifted = s.hasOffsetFunction() && !at.isEmpty() && moves(s, shape);
            for (AABB a : at.toAabbs()) {
                if (shifted) a = a.move(s.getOffset(BlockPos.ZERO).reverse());
                if (!firstBox) out.append(",");
                firstBox = false;
                out.append("[").append(a.minX).append(",").append(a.minY).append(",").append(a.minZ).append(",")
                    .append(a.maxX).append(",").append(a.maxY).append(",").append(a.maxZ).append("]");
            }
            out.append("]");
        }
        out.append("]");
    }

    /** A block may have an offset its shape ignores (tall grass is only drawn shifted). */
    static boolean moves(BlockState s, Shape shape) {
        double here = shape.of(s, EmptyBlockGetter.INSTANCE, BlockPos.ZERO, CollisionContext.empty()).bounds().minX;
        for (int x = 1; x < 16; x++) {
            if (shape.of(s, EmptyBlockGetter.INSTANCE, new BlockPos(x, 0, 0), CollisionContext.empty()).bounds().minX != here) return true;
        }
        return false;
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        collect(Class.forName("net.minecraft.world.level.block.state.properties.BlockStateProperties"));
        for (Block b : BuiltInRegistries.BLOCK) {
            for (Class<?> c = b.getClass(); c != Object.class; c = c.getSuperclass()) collect(c);
        }
        StringBuilder out = new StringBuilder("{\"blocks\":[");
        boolean firstBlock = true;
        for (Block b : BuiltInRegistries.BLOCK) {
            if (!firstBlock) out.append(",");
            firstBlock = false;
            BlockState first = b.getStateDefinition().getPossibleStates().get(0);
            out.append("{\"name\":").append(json(BuiltInRegistries.BLOCK.getKey(b).toString()))
                .append(",\"first\":").append(Block.getId(first))
                .append(",\"default\":").append(Block.getId(b.defaultBlockState()))
                .append(",\"props\":[");
            boolean firstProp = true;
            for (Property<?> p : b.getStateDefinition().getProperties()) {
                if (!firstProp) out.append(",");
                firstProp = false;
                String constant = CONSTANTS.get(p);
                if (constant == null) throw new IllegalStateException("no constant for " + p + " on " + b);
                out.append("{\"const\":").append(json(constant)).append(",\"name\":").append(json(p.getName()))
                    .append(",\"type\":").append(json(p.getValueClass().getSimpleName()))
                    .append(",\"values\":[");
                boolean firstValue = true;
                for (Object v : p.getPossibleValues()) {
                    if (!firstValue) out.append(",");
                    firstValue = false;
                    out.append(json(value(v)));
                }
                out.append("]}");
            }
            out.append("]}");
        }
        out.append("],\"items\":[");
        boolean firstItem = true;
        for (Item item : BuiltInRegistries.ITEM) {
            if (!firstItem) out.append(",");
            firstItem = false;
            out.append("{\"name\":").append(json(BuiltInRegistries.ITEM.getKey(item).toString()));
            if (item instanceof BlockItem b) {
                out.append(",\"block\":").append(json(BuiltInRegistries.BLOCK.getKey(b.getBlock()).toString()));
            }
            out.append("}");
        }
        out.append("],\"offsets\":{");
        boolean firstOffset = true;
        for (Block b : BuiltInRegistries.BLOCK) {
            BlockState s = b.defaultBlockState();
            if (!s.hasOffsetFunction() || !moves(s, BlockState::getShape)) continue;
            if (!firstOffset) out.append(",");
            firstOffset = false;
            // At the origin every axis sits at its lowest offset.
            Vec3 lowest = s.getOffset(BlockPos.ZERO);
            out.append(json(BuiltInRegistries.BLOCK.getKey(b).toString())).append(":[").append(-lowest.x).append(",").append(-lowest.y).append("]");
        }
        out.append("}");
        shapes(out, "collision", BlockState::getCollisionShape);
        shapes(out, "outline", BlockState::getShape);
        Files.writeString(Path.of(args[0]), out.append("}\n"));
    }
}
