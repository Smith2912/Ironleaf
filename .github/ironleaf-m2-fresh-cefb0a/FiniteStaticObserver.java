/* Ironleaf 29-association successor to the original finite static observer.
 * STATIC29_SOURCE_MANIFEST.json records the retained source facts for public APIs.
 * SOURCE ONLY: not compiled or executed as part of its preparation.
 */
import java.io.InputStream;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.net.URI;
import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.nio.file.attribute.BasicFileAttributes;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Collection;
import java.util.HashSet;
import java.util.HexFormat;
import java.util.IdentityHashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.TreeMap;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/** Twenty-nine finite static identities only; never an activation or effective-resource certificate. */
public final class FiniteStaticObserver {
    private static final int REQUEST_LIMIT = 16_384;
    private static final int RECEIPT_LIMIT = 65_536;
    private static final long JAR_LIMIT = 134_217_728L;
    private static final String OUTER_SHA =
            "d052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64";
    private static final String INNER_ENTRY = "META-INF/versions/26.3/server-26.3.jar";
    private static final String[] ITEM_ROLES =
            {"log", "planks", "stick", "table", "cobble", "wood_pick", "stone_pick"};
    private static final String[] STATE_ROLES =
            {"air", "log", "stone", "cobble", "planks", "table"};
    private static final String[] REQUEST_FIELDS = {
            "schema", "phase", "outer_jar", "server_jar", "log", "planks",
            "state.air.properties", "state.log.properties", "state.stone.properties",
            "state.cobble.properties", "state.planks.properties", "state.table.properties",
            "protected.count", "protected.0.key", "protected.0.properties",
            "raw_block.netherrack.key", "raw_block.magma_block.key",
            "raw_entity_type.item.key", "raw_data_component_type.damage.key"};
    private static final Class<?>[] NONE = new Class<?>[0];

    private final ClassLoader loader = FiniteStaticObserver.class.getClassLoader();
    private final List<Object> items = new ArrayList<>();
    private final List<Object> states = new ArrayList<>();
    private final List<Object> menuPackets = new ArrayList<>();
    private final List<Object> additionalRawAssociations = new ArrayList<>();
    private final Map<String, Object> origins = new TreeMap<>();
    private Path outerJar;
    private Path serverJar;
    private String innerSha;
    private String requestSha;
    private String stage = "request";
    private boolean bootstrapCompleted;
    private boolean artifactIdentityChecked;
    private Map<String, Object> version;

    private static final class Refused extends Exception {
        final String code;
        Refused(String code) { super(code); this.code = code; }
    }

    private record Selection(String role, String key, Map<String, String> properties) {}
    private record RawSelection(String domain, String role, String key) {}
    private record Request(Path outer, Path server, String log, String planks,
                           List<Selection> selections, List<RawSelection> rawSelections) {}

    public static void main(String[] args) throws Exception {
        // The supervisor owns containment, resource limits, and the process tree.
        // Reserve a NEW receipt in the existing request directory before class loading.
        if (args.length != 2) {
            throw new IllegalArgumentException("two paths required; no probe started");
        }
        Path request = ordinary(Path.of(args[0]), false);
        Path receipt = Path.of(args[1]).toAbsolutePath().normalize();
        Path parent = ordinary(receipt.getParent(), true);
        require(parent.equals(request.getParent()), "RECEIPT_DIRECTORY");
        require(!Files.exists(receipt, LinkOption.NOFOLLOW_LINKS), "RECEIPT_EXISTS");
        FiniteStaticObserver observer = new FiniteStaticObserver();
        int exit = 2;
        try (FileChannel output = FileChannel.open(receipt,
                StandardOpenOption.CREATE_NEW, StandardOpenOption.WRITE)) {
            Map<String, Object> result;
            try {
                byte[] bytes = boundedRead(request, REQUEST_LIMIT);
                observer.requestSha = digest(bytes);
                Request input = parse(bytes);
                observer.observe(input);
                result = observer.receipt("STATIC_IDENTITIES_OBSERVED", null, null);
                exit = 0;
            } catch (Refused failure) {
                result = observer.receipt("REFUSED", failure.code, null);
            } catch (Exception | LinkageError failure) {
                // Do not export arbitrary exception messages, class bodies or stack traces.
                result = observer.receipt("REFUSED", "INITIALIZATION_OR_REFLECTION_FAILURE",
                        failure.getClass().getName());
            }
            byte[] encoded = (json(result) + "\n").getBytes(StandardCharsets.UTF_8);
            if (encoded.length > RECEIPT_LIMIT) {
                exit = 2;
                observer.items.clear(); observer.states.clear(); observer.menuPackets.clear();
                observer.additionalRawAssociations.clear();
                observer.origins.clear();
                encoded = (json(observer.receipt("REFUSED", "RECEIPT_LIMIT", null))
                        + "\n").getBytes(StandardCharsets.UTF_8);
                require(encoded.length <= RECEIPT_LIMIT, "MINIMAL_RECEIPT_LIMIT");
            }
            ByteBuffer buffer = ByteBuffer.wrap(encoded);
            while (buffer.hasRemaining()) { output.write(buffer); }
            output.force(true);
        }
        // Official bootstrap may leave executors. External supervision must still reap them.
        System.exit(exit);
    }

    private static Request parse(byte[] bytes) throws Exception {
        for (byte value : bytes) {
            require(value == 9 || value == 10 || value == 13
                    || (value >= 32 && value <= 126), "REQUEST_ASCII");
        }
        Map<String, String> fields = new LinkedHashMap<>();
        for (String raw : new String(bytes, StandardCharsets.US_ASCII).split("\n", -1)) {
            String line = raw.endsWith("\r") ? raw.substring(0, raw.length() - 1) : raw;
            require(line.length() <= 2_048, "REQUEST_LINE_LIMIT");
            if (line.isEmpty() || line.startsWith("#")) { continue; }
            require(line.equals(line.strip()), "REQUEST_WHITESPACE");
            int split = line.indexOf('=');
            require(split > 0 && split < line.length() - 1, "REQUEST_SYNTAX");
            String key = line.substring(0, split), value = line.substring(split + 1);
            require(key.matches("[a-z0-9_.]+") && value.equals(value.strip()),
                    "REQUEST_SYNTAX");
            require(fields.putIfAbsent(key, value) == null, "REQUEST_DUPLICATE");
        }
        require(List.copyOf(fields.keySet()).equals(List.of(REQUEST_FIELDS)),
                "REQUEST_FIELDS_OR_ORDER");
        require("ironleaf-static-selectors-v2".equals(take(fields, "schema")),
                "REQUEST_SCHEMA");
        require("static-only".equals(take(fields, "phase")), "REQUEST_PHASE");
        Path outer = absolute(take(fields, "outer_jar"));
        Path server = absolute(take(fields, "server_jar"));
        String log = symbol(take(fields, "log"));
        String planks = symbol(take(fields, "planks"));
        // ROOT's explicit controlled-yard choice; no other species is admitted here.
        require(log.equals("minecraft:oak_log") && planks.equals("minecraft:oak_planks"),
                "UNSUPPORTED_WOOD_SELECTION");
        String countWord = take(fields, "protected.count");
        require(countWord.equals("1"), "PROTECTED_SELECTION_COUNT");
        int count = Integer.parseInt(countWord);
        List<Selection> selections = new ArrayList<>();
        for (String role : STATE_ROLES) {
            Map<String, String> selected = properties(take(fields, "state." + role + ".properties"));
            require(selected.equals(role.equals("log") ? Map.of("axis", "y") : Map.of()),
                    "UNSUPPORTED_BASE_PROPERTIES");
            selections.add(new Selection(role, blockKey(role, log, planks), selected));
        }
        Set<String> keys = new HashSet<>();
        for (Selection selection : selections) {
            require(keys.add(selection.key()), "STATE_KEY_ALIAS");
        }
        for (int index = 0; index < count; index++) {
            String key = symbol(take(fields, "protected." + index + ".key"));
            require(keys.add(key), "PROTECTED_KEY_ALIAS");
            Map<String, String> selected = properties(take(fields,
                    "protected." + index + ".properties"));
            require(key.equals("minecraft:bedrock") && selected.isEmpty(),
                    "PROTECTED_SELECTION");
            selections.add(new Selection("protected_" + index, key, selected));
        }
        String netherrack = symbol(take(fields, "raw_block.netherrack.key"));
        String magma = symbol(take(fields, "raw_block.magma_block.key"));
        String entityItem = symbol(take(fields, "raw_entity_type.item.key"));
        String damage = symbol(take(fields, "raw_data_component_type.damage.key"));
        require(netherrack.equals("minecraft:netherrack")
                && magma.equals("minecraft:magma_block")
                && entityItem.equals("minecraft:item")
                && damage.equals("minecraft:damage"), "ADDITIONAL_RAW_SELECTION");
        require(keys.add(netherrack) && keys.add(magma), "BLOCK_KEY_ALIAS");
        require(fields.isEmpty(), "REQUEST_UNKNOWN_FIELD");
        return new Request(outer, server, log, planks, List.copyOf(selections), List.of(
                new RawSelection("block", "netherrack", netherrack),
                new RawSelection("block", "magma_block", magma),
                new RawSelection("entity_type", "item", entityItem),
                new RawSelection("data_component_type", "damage", damage)));
    }

    private static Map<String, String> properties(String text) throws Refused {
        Map<String, String> values = new TreeMap<>();
        if (text.equals("-")) { return values; }
        require(text.length() <= 512, "PROPERTY_LIMIT");
        String previous = "";
        for (String pair : text.split(",", -1)) {
            String[] parts = pair.split("=", -1);
            require(parts.length == 2 && parts[0].matches("[a-z0-9_]{1,32}")
                    && parts[1].matches("[a-z0-9_]{1,32}"), "PROPERTY_SYNTAX");
            require(parts[0].compareTo(previous) > 0, "PROPERTY_ORDER_OR_DUPLICATE");
            previous = parts[0]; values.put(parts[0], parts[1]);
            require(values.size() <= 8, "PROPERTY_LIMIT");
        }
        return values;
    }

    private void observe(Request input) throws Exception {
        stage = "artifact_identity";
        outerJar = ordinary(input.outer(), false);
        serverJar = ordinary(input.server(), false);
        require(!outerJar.equals(serverJar), "JAR_ALIAS");
        require(shaFile(outerJar).equals(OUTER_SHA), "OFFICIAL_OUTER_HASH");
        innerSha = shaFile(serverJar);
        // Read one already-pinned bundled entry, never extract or execute the bundler.
        try (ZipFile zip = new ZipFile(outerJar.toFile())) {
            int matches = 0, entries = 0;
            for (var iterator = zip.entries(); iterator.hasMoreElements();) {
                ZipEntry entry = iterator.nextElement();
                require(++entries <= 512, "OUTER_ENTRY_LIMIT");
                if (entry.getName().equals(INNER_ENTRY)) { matches++; }
            }
            require(matches == 1, "INNER_ENTRY_IDENTITY");
            ZipEntry entry = zip.getEntry(INNER_ENTRY);
            require(!entry.isDirectory() && entry.getSize() > 0
                    && entry.getSize() <= JAR_LIMIT, "INNER_ENTRY_LIMIT");
            try (InputStream stream = zip.getInputStream(entry)) {
                require(hashStream(stream, JAR_LIMIT).equals(innerSha), "INNER_JAR_HASH");
            }
        }
        artifactIdentityChecked = true;
        require(Runtime.version().feature() == 25, "JAVA_VERSION");
        stage = "version";
        Class<?> shared = type("net.minecraft.SharedConstants");
        call(shared, null, "tryDetectVersion", NONE);
        Object current = call(shared, null, "getCurrentVersion", NONE);
        Class<?> worldVersion = type("net.minecraft.WorldVersion");
        require(worldVersion.isInstance(current), "VERSION_TYPE");
        Object name = call(worldVersion, current, "name", NONE);
        int protocol = number(call(worldVersion, current, "protocolVersion", NONE));
        Object data = call(worldVersion, current, "dataVersion", NONE);
        int dataVersion = number(call(type("net.minecraft.world.level.storage.DataVersion"),
                data, "version", NONE));
        require("26.3".equals(name) && protocol == 777 && dataVersion == 5023,
                "TARGET_VERSION");
        version = object("name", name, "protocol", protocol, "data_version", dataVersion,
                "java_feature", 25);
        stage = "bootstrap";
        call(type("net.minecraft.server.Bootstrap"), null, "bootStrap", NONE);
        bootstrapCompleted = true;

        stage = "items";
        Object itemRegistry = registry("ITEM", "minecraft:item");
        Set<Integer> itemIds = new HashSet<>();
        for (String role : ITEM_ROLES) {
            String key = itemKey(role, input.log(), input.planks());
            Object value = lookup(itemRegistry, key);
            require(type("net.minecraft.world.item.Item").isInstance(value), "ITEM_TYPE");
            int id = rawId(itemRegistry, key, value);
            require(itemIds.add(id), "ITEM_ID_ALIAS");
            items.add(object("role", role, "key", key, "observed_raw_id", id,
                    "status", "initialized_static", "source_expected", null,
                    "reverse_identity_checked", true));
        }

        stage = "states";
        Object blockRegistry = registry("BLOCK", "minecraft:block");
        Class<?> block = type("net.minecraft.world.level.block.Block");
        Class<?> stateType = type("net.minecraft.world.level.block.state.BlockState");
        Class<?> stateBase = type("net.minecraft.world.level.block.state.BlockBehaviour$BlockStateBase");
        Class<?> holder = type("net.minecraft.world.level.block.state.StateHolder");
        Class<?> propertyType = type("net.minecraft.world.level.block.state.properties.Property");
        Class<?> idMap = type("net.minecraft.core.IdMap");
        Object stateMap = field(block, "BLOCK_STATE_REGISTRY");
        require(idMap.isInstance(stateMap), "STATE_MAP_TYPE");
        Set<Integer> globalIds = new HashSet<>(), rawBlockIds = new HashSet<>();
        for (Selection selection : input.selections()) {
            Object owner = lookup(blockRegistry, selection.key());
            require(block.isInstance(owner), "BLOCK_TYPE");
            int raw = rawId(blockRegistry, selection.key(), owner);
            require(rawBlockIds.add(raw), "BLOCK_RAW_ID_ALIAS");
            Object state = call(block, owner, "defaultBlockState", NONE);
            require(stateType.isInstance(state), "STATE_TYPE");
            require(call(stateBase, state, "getBlock", NONE) == owner, "STATE_OWNER");
            Object listed = call(holder, state, "getProperties", NONE);
            require(listed instanceof Collection<?>, "PROPERTIES_TYPE");
            Collection<?> propertyList = (Collection<?>) listed;
            require(propertyList.size() <= 8, "PROPERTY_LIMIT");
            Map<String, String> actual = new TreeMap<>();
            for (Object property : propertyList) {
                require(propertyType.isInstance(property), "PROPERTY_TYPE");
                String propertyName = text(call(propertyType, property, "getName", NONE));
                Object propertyValue = call(holder, state, "getValue",
                        new Class<?>[]{propertyType}, property);
                String propertyWord = text(call(propertyType, property, "getName",
                        new Class<?>[]{Comparable.class}, propertyValue));
                require(actual.putIfAbsent(propertyName, propertyWord) == null,
                        "PROPERTY_ALIAS");
            }
            // No mutating setValue, arbitrary state search, omitted defaults, or guessed axis.
            require(actual.equals(selection.properties()), "UNSUPPORTED_OR_MISSING_PROPERTIES");
            int global = number(call(idMap, stateMap, "getId", new Class<?>[]{Object.class}, state));
            require(global >= 0 && globalIds.add(global), "STATE_ID_ALIAS_OR_MISSING");
            require(call(idMap, stateMap, "byId", new Class<?>[]{int.class}, global) == state,
                    "STATE_DIRECT_REVERSE");
            require(number(call(block, null, "getId", new Class<?>[]{stateType}, state)) == global,
                    "STATE_FORWARD");
            require(call(block, null, "stateById", new Class<?>[]{int.class}, global) == state,
                    "STATE_REVERSE");
            // The direct IdMapper roundtrip above observes air's initialized ID.
            // The candidate profile's air=0 expectation below is reported, never
            // used to refuse or replace that independent value. Block.getId also
            // has a zero fallback, so it cannot serve as the sole ID witness.
            Integer expected = switch (selection.role()) {
                case "air" -> 0; case "stone" -> 1; case "cobble" -> 14; default -> null;
            };
            states.add(object("role", selection.role(), "key", selection.key(),
                    "observed_raw_block_id", raw, "observed_global_state_id", global,
                    "properties", actual, "default_state", true,
                    "status", "initialized_static", "source_expected", expected,
                    "source_expected_agrees", expected == null ? null : expected == global,
                    "reverse_identity_checked", true));
        }

        stage = "additional_raw_registries";
        Object entityRegistry = registry("ENTITY_TYPE", "minecraft:entity_type");
        Object componentRegistry = registry("DATA_COMPONENT_TYPE", "minecraft:data_component_type");
        Set<Integer> rawEntityIds = new HashSet<>(), rawComponentIds = new HashSet<>();
        for (RawSelection selection : input.rawSelections()) {
            Object selectedRegistry = switch (selection.domain()) {
                case "block" -> blockRegistry;
                case "entity_type" -> entityRegistry;
                case "data_component_type" -> componentRegistry;
                default -> throw new Refused("RAW_DOMAIN");
            };
            String typeName = switch (selection.domain()) {
                case "block" -> "net.minecraft.world.level.block.Block";
                case "entity_type" -> "net.minecraft.world.entity.EntityType";
                case "data_component_type" -> "net.minecraft.core.component.DataComponentType";
                default -> throw new Refused("RAW_DOMAIN");
            };
            Object value = lookup(selectedRegistry, selection.key());
            require(type(typeName).isInstance(value), "ADDITIONAL_RAW_TYPE");
            Object declared = switch (selection.domain() + ":" + selection.role()) {
                case "block:netherrack" -> field(type("net.minecraft.world.level.block.Blocks"), "NETHERRACK");
                case "block:magma_block" -> field(type("net.minecraft.world.level.block.Blocks"), "MAGMA_BLOCK");
                case "entity_type:item" -> field(type("net.minecraft.world.entity.EntityTypes"), "ITEM");
                case "data_component_type:damage" -> field(type("net.minecraft.core.component.DataComponents"), "DAMAGE");
                default -> throw new Refused("RAW_SELECTION_ROLE");
            };
            require(declared == value, "ADDITIONAL_RAW_CONSTANT_IDENTITY");
            int raw = rawId(selectedRegistry, selection.key(), value);
            Set<Integer> seen = switch (selection.domain()) {
                case "block" -> rawBlockIds;
                case "entity_type" -> rawEntityIds;
                case "data_component_type" -> rawComponentIds;
                default -> throw new Refused("RAW_DOMAIN");
            };
            require(seen.add(raw), "ADDITIONAL_RAW_ID_ALIAS");
            additionalRawAssociations.add(object("domain", selection.domain(),
                    "role", selection.role(), "key", selection.key(),
                    "registry_owner_key", "minecraft:" + selection.domain(),
                    "observed_raw_id", raw, "source_expected", null,
                    "status", "initialized_static_raw_registry",
                    "reverse_identity_checked", true));
        }

        stage = "menu_and_packets";
        Object menu = registry("MENU", "minecraft:menu");
        Object crafting = lookup(menu, "minecraft:crafting");
        require(type("net.minecraft.world.inventory.MenuType").isInstance(crafting), "MENU_TYPE");
        require(field(type("net.minecraft.world.inventory.MenuType"), "CRAFTING") == crafting,
                "CRAFTING_OBJECT_IDENTITY");
        int craftingId = rawId(menu, "minecraft:crafting", crafting);
        menuPackets.add(object("kind", "menu", "key", "minecraft:crafting",
                "phase", null, "direction", null, "observed_id", craftingId,
                "source_expected", 12, "source_expected_agrees", craftingId == 12,
                "status", "initialized_static", "reverse_identity_checked", true));
        packets("CLIENTBOUND_TEMPLATE", "clientbound", new String[]{
                "CLIENTBOUND_OPEN_SCREEN", "CLIENTBOUND_CONTAINER_CLOSE"},
                new String[]{"minecraft:open_screen", "minecraft:container_close"}, new int[]{60, 17});
        packets("SERVERBOUND_TEMPLATE", "serverbound", new String[]{"SERVERBOUND_CONTAINER_CLOSE"},
                new String[]{"minecraft:container_close"}, new int[]{19});
        require(items.size() == 7 && states.size() == input.selections().size()
                && menuPackets.size() == 4 && additionalRawAssociations.size() == 4,
                "INCOMPLETE_ROWS");
        stage = "artifact_bookend";
        artifactIdentityChecked = shaFile(outerJar).equals(OUTER_SHA)
                && shaFile(serverJar).equals(innerSha);
        require(artifactIdentityChecked, "ARTIFACT_CHANGED");
        stage = "complete_static_only";
    }

    private void packets(String templateField, String direction, String[] targetFields,
                         String[] keys, int[] expected) throws Exception {
        Class<?> detailsType = type("net.minecraft.network.ProtocolInfo$Details");
        Class<?> providerType = type("net.minecraft.network.ProtocolInfo$DetailsProvider");
        Class<?> visitorType = type("net.minecraft.network.ProtocolInfo$Details$PacketVisitor");
        Class<?> packetType = type("net.minecraft.network.protocol.PacketType");
        Class<?> flowType = type("net.minecraft.network.protocol.PacketFlow");
        Object template = field(type("net.minecraft.network.protocol.game.GameProtocols"), templateField);
        Object details = call(providerType, template, "details", NONE);
        require(detailsType.isInstance(details), "DETAILS_TYPE");
        Object phase = call(detailsType, details, "id", NONE);
        Object flow = call(detailsType, details, "flow", NONE);
        require("play".equals(call(type("net.minecraft.network.ConnectionProtocol"), phase, "id", NONE))
                && direction.equals(call(flowType, flow, "id", NONE)), "PROTOCOL_DIRECTION");
        Object[] targets = new Object[targetFields.length];
        int[] found = new int[targetFields.length];
        java.util.Arrays.fill(found, -1);
        for (int i = 0; i < targets.length; i++) {
            targets[i] = field(type("net.minecraft.network.protocol.game.GamePacketTypes"), targetFields[i]);
            require(packetType.isInstance(targets[i]), "PACKET_TYPE");
            require(keys[i].equals(text(call(packetType, targets[i], "id", NONE))), "PACKET_KEY");
            require(call(packetType, targets[i], "flow", NONE) == flow, "PACKET_FLOW");
        }
        Set<Integer> indices = new HashSet<>();
        IdentityHashMap<Object, Boolean> identities = new IdentityHashMap<>();
        InvocationHandler handler = (proxy, method, args) -> {
            if (method.getDeclaringClass() == Object.class) {
                return switch (method.getName()) {
                    case "hashCode" -> System.identityHashCode(proxy);
                    case "equals" -> proxy == args[0];
                    case "toString" -> "finite-packet-visitor";
                    default -> throw new Refused("PROXY_OBJECT_METHOD");
                };
            }
            require(method.getName().equals("accept") && args != null && args.length == 2,
                    "VISITOR_METHOD");
            require(packetType.isInstance(args[0]) && args[1] instanceof Integer,
                    "VISITOR_ARGUMENTS");
            int id = (Integer) args[1];
            require(id >= 0 && indices.size() < 256 && indices.add(id), "PACKET_INDEX_ALIAS_OR_LIMIT");
            require(identities.put(args[0], Boolean.TRUE) == null, "PACKET_TYPE_ALIAS");
            for (int i = 0; i < targets.length; i++) {
                if (args[0] == targets[i]) {
                    require(found[i] == -1, "PACKET_TARGET_ALIAS"); found[i] = id;
                }
            }
            return null;
        };
        Object visitor = Proxy.newProxyInstance(loader, new Class<?>[]{visitorType}, handler);
        call(detailsType, details, "listPackets", new Class<?>[]{visitorType}, visitor);
        for (int i = 0; i < targets.length; i++) {
            require(found[i] >= 0, "PACKET_TARGET_MISSING");
            menuPackets.add(object("kind", "packet", "key", keys[i], "phase", "play",
                    "direction", direction, "observed_id", found[i], "source_expected", expected[i],
                    "source_expected_agrees", found[i] == expected[i],
                    "status", "initialized_static_protocol_details", "reverse_identity_checked", true));
        }
    }

    private Object registry(String field, String expectedKey) throws Exception {
        Class<?> api = type("net.minecraft.core.Registry");
        Object value = field(type("net.minecraft.core.registries.BuiltInRegistries"), field);
        require(api.isInstance(value), "REGISTRY_TYPE");
        Object key = call(api, value, "key", NONE);
        require(expectedKey.equals(text(call(type("net.minecraft.resources.ResourceKey"),
                key, "identifier", NONE))), "REGISTRY_OWNER_KEY");
        return value;
    }

    private Object lookup(Object registry, String key) throws Exception {
        Class<?> api = type("net.minecraft.core.Registry");
        Class<?> identifier = type("net.minecraft.resources.Identifier");
        Object id = call(identifier, null, "parse", new Class<?>[]{String.class}, key);
        require(Boolean.TRUE.equals(call(api, registry, "containsKey", new Class<?>[]{identifier}, id)),
                "KEY_MISSING");
        Object optional = call(api, registry, "get", new Class<?>[]{identifier}, id);
        require(optional instanceof Optional<?>, "HOLDER_OPTIONAL_TYPE");
        Object holder = ((Optional<?>) optional).orElseThrow(() -> new Refused("HOLDER_MISSING"));
        Object value = call(type("net.minecraft.core.Holder"), holder, "value", NONE);
        require(value != null && key.equals(text(call(api, registry, "getKey",
                new Class<?>[]{Object.class}, value))), "KEY_VALUE_REVERSE");
        return value;
    }

    private int rawId(Object registry, String key, Object value) throws Exception {
        Class<?> api = type("net.minecraft.core.Registry");
        Class<?> idMap = type("net.minecraft.core.IdMap");
        int id = number(call(api, registry, "getId", new Class<?>[]{Object.class}, value));
        require(id >= 0 && call(idMap, registry, "byId", new Class<?>[]{int.class}, id) == value,
                "RAW_ID_REVERSE");
        require(lookup(registry, key) == value, "KEY_REVERSE_CHANGED");
        return id;
    }

    private Class<?> type(String name) throws Exception {
        require(name.startsWith("net.minecraft."), "CLASS_SCOPE");
        Class<?> result = Class.forName(name, false, loader);
        // Declared APIs are inspected without setAccessible/private implementation access.
        URI location = result.getProtectionDomain().getCodeSource().getLocation().toURI();
        require("file".equals(location.getScheme()), "CLASS_ORIGIN_SCHEME");
        Path source = ordinary(Path.of(location), false);
        require(serverJar.equals(source), "CLASS_ORIGIN_JAR");
        require(origins.size() < 64 || origins.containsKey(name), "CLASS_ORIGIN_LIMIT");
        origins.put(name, source.toString());
        return result;
    }

    private static Object call(Class<?> api, Object target, String name,
                               Class<?>[] parameters, Object... args) throws Exception {
        Method method = api.getMethod(name, parameters);
        return method.invoke(target, args);
    }

    private static Object field(Class<?> api, String name) throws Exception {
        return api.getField(name).get(null);
    }

    private Map<String, Object> receipt(String status, String refusal, String errorClass) {
        return object("schema", "ironleaf-static-initialization-receipt-v2", "status", status,
                "stage", stage, "refusal_code", refusal, "error_class", errorClass,
                "request_sha256", requestSha, "version", version,
                "bootstrap_completed", bootstrapCompleted,
                "pinned_outer_sha256", OUTER_SHA, "candidate_server_sha256", innerSha,
                "artifact_identity_checked", artifactIdentityChecked,
                "class_origins", origins, "items", items, "states", states,
                "menu_and_packets", menuPackets,
                "additional_raw_associations", additionalRawAssociations,
                "association_count", 29, "fact_authority", "CHILD_CLAIM_ONLY",
                "effective_components", "UNOBSERVED", "effective_tags", "UNOBSERVED",
                "effective_resource_context", "UNOBSERVED", "actual_codec_binding", "UNOBSERVED",
                "outgoing_ironleaf_configuration", "UNOBSERVED", "current_native_menu", "UNOBSERVED",
                "client_acceptance", "UNOBSERVED", "save_state", "UNTOUCHED",
                "activation_eligible", false,
                "packet_reverse_check_scope", "unique runtime details callback type/index association; no bound codec or wire packet observed");
    }

    private static Path ordinary(Path path, boolean directory) throws Exception {
        require(path != null, "PATH_MISSING");
        Path normalized = path.toAbsolutePath().normalize();
        for (Path current = normalized; current != null; current = current.getParent()) {
            BasicFileAttributes attrs = Files.readAttributes(current,
                    BasicFileAttributes.class, LinkOption.NOFOLLOW_LINKS);
            require(!attrs.isSymbolicLink() && !attrs.isOther(), "PATH_LINK_OR_OTHER");
            require(current.equals(normalized) ? (directory ? attrs.isDirectory() : attrs.isRegularFile())
                    : attrs.isDirectory(), "PATH_KIND");
        }
        return normalized.toRealPath(LinkOption.NOFOLLOW_LINKS);
    }

    private static Path absolute(String value) throws Refused {
        Path path = Path.of(value);
        require(path.isAbsolute(), "PATH_NOT_ABSOLUTE");
        return path.normalize();
    }

    private static byte[] boundedRead(Path path, int limit) throws Exception {
        try (InputStream stream = Files.newInputStream(path)) {
            byte[] bytes = stream.readNBytes(limit + 1);
            require(bytes.length <= limit, "REQUEST_LIMIT");
            return bytes;
        }
    }

    private static String shaFile(Path path) throws Exception {
        ordinary(path, false);
        BasicFileAttributes before = Files.readAttributes(path, BasicFileAttributes.class,
                LinkOption.NOFOLLOW_LINKS);
        require(before.size() > 0 && before.size() <= JAR_LIMIT && before.fileKey() != null,
                "JAR_SIZE_OR_IDENTITY");
        String sha;
        try (InputStream stream = Files.newInputStream(path)) { sha = hashStream(stream, JAR_LIMIT); }
        BasicFileAttributes after = Files.readAttributes(path, BasicFileAttributes.class,
                LinkOption.NOFOLLOW_LINKS);
        require(before.fileKey().equals(after.fileKey()) && before.size() == after.size()
                && before.lastModifiedTime().equals(after.lastModifiedTime()), "JAR_CHANGED");
        return sha;
    }

    private static String hashStream(InputStream stream, long limit) throws Exception {
        MessageDigest hash = MessageDigest.getInstance("SHA-256");
        byte[] buffer = new byte[8_192];
        long total = 0;
        for (int count; (count = stream.read(buffer)) != -1;) {
            total += count; require(total <= limit, "STREAM_LIMIT"); hash.update(buffer, 0, count);
        }
        return HexFormat.of().formatHex(hash.digest());
    }

    private static String digest(byte[] value) throws Exception {
        return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(value));
    }

    private static String take(Map<String, String> values, String key) throws Refused {
        String value = values.remove(key); require(value != null, "REQUEST_MISSING_FIELD"); return value;
    }

    private static String symbol(String value) throws Refused {
        require(value.matches("minecraft:[a-z0-9_/.]{1,96}"), "SYMBOL_SYNTAX"); return value;
    }

    private static String text(Object value) throws Refused {
        require(value != null, "TEXT_MISSING");
        String text = value.toString(); require(text.length() <= 128, "TEXT_LIMIT"); return text;
    }

    private static int number(Object value) throws Refused {
        require(value instanceof Integer, "INTEGER_TYPE"); return (Integer) value;
    }

    private static String blockKey(String role, String log, String planks) throws Refused {
        return switch (role) {
            case "air" -> "minecraft:air"; case "log" -> log; case "stone" -> "minecraft:stone";
            case "cobble" -> "minecraft:cobblestone"; case "planks" -> planks;
            case "table" -> "minecraft:crafting_table"; default -> throw new Refused("BLOCK_ROLE");
        };
    }

    private static String itemKey(String role, String log, String planks) throws Refused {
        return switch (role) {
            case "log" -> log; case "planks" -> planks; case "stick" -> "minecraft:stick";
            case "table" -> "minecraft:crafting_table"; case "cobble" -> "minecraft:cobblestone";
            case "wood_pick" -> "minecraft:wooden_pickaxe"; case "stone_pick" -> "minecraft:stone_pickaxe";
            default -> throw new Refused("ITEM_ROLE");
        };
    }

    private static void require(boolean condition, String code) throws Refused {
        if (!condition) { throw new Refused(code); }
    }

    private static Map<String, Object> object(Object... pairs) {
        Map<String, Object> value = new LinkedHashMap<>();
        for (int i = 0; i < pairs.length; i += 2) { value.put((String) pairs[i], pairs[i + 1]); }
        return value;
    }

    private static String json(Object value) {
        if (value == null) { return "null"; }
        if (value instanceof Boolean || value instanceof Integer) { return value.toString(); }
        if (value instanceof Map<?, ?> map) {
            List<String> parts = new ArrayList<>();
            for (Map.Entry<?, ?> entry : map.entrySet()) {
                parts.add(json((String) entry.getKey()) + ":" + json(entry.getValue()));
            }
            return "{" + String.join(",", parts) + "}";
        }
        if (value instanceof Collection<?> list) {
            List<String> parts = new ArrayList<>();
            for (Object entry : list) { parts.add(json(entry)); }
            return "[" + String.join(",", parts) + "]";
        }
        if (!(value instanceof String text)) { throw new IllegalArgumentException("JSON type"); }
        StringBuilder result = new StringBuilder("\"");
        for (int index = 0; index < text.length(); index++) {
            char c = text.charAt(index);
            switch (c) {
                case '"' -> result.append("\\\""); case '\\' -> result.append("\\\\");
                case '\n' -> result.append("\\n"); case '\r' -> result.append("\\r");
                case '\t' -> result.append("\\t");
                default -> {
                    if (c < 32) { result.append(String.format("\\u%04x", (int) c)); }
                    else { result.append(c); }
                }
            }
        }
        return result.append('"').toString();
    }
}
