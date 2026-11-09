-----
-- Sensor group definition. Storage information remain at the individual sensors
-----
CREATE TABLE IF NOT EXISTS sensor_group (
    id          uuid DEFAULT gen_random_uuid() PRIMARY KEY,
    name        varchar(50) UNIQUE NOT NULL,
    description text,
    owner       uuid REFERENCES users(id)
);

-----
-- Shared column schema for a group sensor
-----
CREATE TABLE IF NOT EXISTS sensor_group_schema (
    group_id   uuid    NOT NULL REFERENCES sensor_group(id),
    col_name   varchar(50) NOT NULL,
    col_type   integer NOT NULL,
    col_unit   varchar(10),
    col_ingest integer DEFAULT 0 NOT NULL,
    PRIMARY KEY (group_id, col_name)
);

-----
-- Optional sensor group membership
-----
ALTER TABLE sensor ADD COLUMN IF NOT EXISTS group_id uuid REFERENCES sensor_group(id);

--- No longer needed
ALTER TABLE sensor DROP COLUMN IF EXISTS tbl_name;

------------------------------------------------------------------------------------------------------------------------
----------------------------------------------------- COLUMN MODES -----------------------------------------------------
------------------------------------------------------------------------------------------------------------------------

-----
-- -- Incremental sensor data ingest trigger that can differentiate between single sensor and sensor group tables (filter predicate).
-----
DROP FUNCTION IF EXISTS create_sensor_column_ingest_incremental(character varying, character varying);  -- Drop old function to avoid duplicated logic

CREATE OR REPLACE FUNCTION create_sensor_column_ingest_incremental(tbl character varying, col character varying, group_mode boolean) RETURNS void
    LANGUAGE plpgsql
    AS $_$
DECLARE
    hash_val text := hashed_col_name(tbl, col, 8);
    sensor_filter text := CASE
        WHEN group_mode THEN 'WHERE sensor_id = NEW.sensor_id'
        ELSE ''
    END;
BEGIN
EXECUTE format('create or replace function %I()
    returns trigger language plpgsql as
    $$
    begin
        new.%I := add_values((select %I from %I %s order by created_at desc limit 1), new.%I);
        return new;
    end;
    $$;',
   'incr_sdata_ingest_' || hash_val, col, col, tbl, sensor_filter, col);

EXECUTE format('create or replace trigger %I before insert on %I
                for each row
                execute function %I()',
               '_' || hash_val || '_ingest', tbl, 'incr_sdata_ingest_' || hash_val);
END;
$_$;

------------------------------------------------------------------------------------------------------------------------
--------------------------------------------- SENSOR / GROUP STORAGE MODES ---------------------------------------------
------------------------------------------------------------------------------------------------------------------------

-- Drop old per-sensor ring buffer trigger generators, replaced by the generic storage mode functions below
DROP FUNCTION IF EXISTS create_ring_buffer_count(character varying, bigint);
DROP FUNCTION IF EXISTS create_ring_buffer_interval(character varying, double precision);

-----
-- Creates a trigger on the target single sensor table to dynamically enforce the configured sensor storage mode. --
-----
CREATE OR REPLACE FUNCTION create_storage_mode_trigger(tbl character varying, sensor uuid)
    RETURNS void
    LANGUAGE plpgsql
    AS $$
BEGIN
EXECUTE format('CREATE OR REPLACE TRIGGER %I
                 AFTER INSERT ON %I
                 REFERENCING NEW TABLE AS inserted
                 FOR EACH STATEMENT
                 EXECUTE FUNCTION trigger_enforce_storage_mode_for(%L)',
               tbl || '_storage_mode_trigger', tbl, sensor);
END;
$$;

----
-- Helper to allow call from trigger func
----
CREATE OR REPLACE FUNCTION trigger_enforce_storage_mode_for() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
    PERFORM enforce_storage_mode_for(TG_TABLE_NAME::regclass, TG_ARGV[0]::uuid);
    RETURN NULL;
END;
$$;

-----
-- Creates a trigger on the target sensor group table to dynamically enforce the configured sensor storage mode.
-- This trigger automatically extracts the inserted sensor from the insertion statements.
-----
CREATE OR REPLACE FUNCTION create_group_storage_mode_trigger(tbl character varying)
    RETURNS void
    LANGUAGE plpgsql
    AS $$
BEGIN
    EXECUTE format('CREATE OR REPLACE TRIGGER %I
                 AFTER INSERT ON %I
                 REFERENCING NEW TABLE AS inserted
                 FOR EACH STATEMENT
                 EXECUTE FUNCTION enforce_group_storage_mode()',
                   tbl || '_storage_mode_trigger', tbl);
END;
$$;

-----
-- Drops the respective storage mode trigger. --
-----
CREATE OR REPLACE FUNCTION drop_storage_mode_trigger(tbl character varying)
    RETURNS void
    LANGUAGE plpgsql
    AS $$
BEGIN
    EXECUTE format('DROP TRIGGER IF EXISTS %I ON %I',
                   tbl || '_storage_mode_trigger', tbl);
END;
$$;

-----
-- Called after each insert !statement! for group data tables that have a configured storage mode and triggers
-- the respective storage mode handling logic.
-----
CREATE OR REPLACE FUNCTION enforce_group_storage_mode() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
DECLARE
    v_sensor_id      uuid;
BEGIN
    -- Loop over all unique sensor_ids within the insertion statement --

    FOR v_sensor_id IN
        SELECT DISTINCT sensor_id
        FROM inserted
    LOOP
        PERFORM enforce_storage_mode_for(TG_TABLE_NAME::regclass, v_sensor_id);
    END LOOP;

    RETURN NULL;
END;
$$;

-----
-- Dynamically retrieves the current storage configuration for the target sensor and calls the static storage mode functions.
-----
CREATE OR REPLACE FUNCTION enforce_storage_mode_for(tbl regclass, sensor_id uuid) RETURNS void
    LANGUAGE plpgsql
    AS $$
DECLARE
    v_group_id       uuid;
    v_storage_type   varchar;
    v_storage_params jsonb;
    v_target_sensor  uuid;
BEGIN
    -- Retrieve storage mode config for the sensor --

    SELECT storage_type, storage_params, group_id
    INTO   v_storage_type, v_storage_params, v_group_id
    FROM   sensor
    WHERE  id = sensor_id;

    -- Determine whether the sensor is in group mode and use its id as the target_sensor for the storage functions --
    v_target_sensor := CASE
        WHEN v_group_id IS NOT NULL THEN sensor_id
        ELSE NULL
    END;

    -- Execute storage logic functions --

    IF v_storage_type = '"RINGBUFFERCOUNT"' THEN
        PERFORM ensure_ring_buffer_count_storage(
            tbl,
            v_target_sensor,
            (v_storage_params->>'count')::bigint
        );

    ELSIF v_storage_type = '"RINGBUFFERINTERVAL"' THEN

        PERFORM ensure_ring_buffer_interval_storage(
            tbl,
            v_target_sensor,
            (v_storage_params->>'interval')::double precision
        );

    END IF;
END;
$$;

-----
-- Function for ensuring the cont-based ring-buffer mechanism that can differentiate between single sensor and sensor group tables (filter predicate).
-- Checks params on call-time instead of compile time to avoid pre-compiled function variants for each individual sensor/group.
-----
CREATE OR REPLACE FUNCTION ensure_ring_buffer_count_storage(tbl regclass, target_sensor uuid, num bigint) RETURNS void
    LANGUAGE plpgsql AS $$
DECLARE
    sensor_filter text := '';
BEGIN
    IF target_sensor IS NOT NULL THEN
        sensor_filter := format('WHERE sensor_id = %L', target_sensor);
END IF;
    EXECUTE format(
        'DELETE FROM %s
         WHERE ctid IN (
             SELECT ctid FROM (
                 SELECT ctid, row_number() OVER (ORDER BY created_at DESC) AS rn
                 FROM %s
                 %s
             ) sub
             WHERE rn > %L
         )',
        tbl, tbl, sensor_filter, num
        );
END;
$$;

-----
-- Function for ensuring the interval-based ring-buffer mechanism that can differentiate between single sensor and sensor group tables (filter predicate).
-- Checks params on call-time instead of compile time to avoid pre-compiled function variants for each individual sensor/group.
-----
CREATE OR REPLACE FUNCTION ensure_ring_buffer_interval_storage(tbl regclass, target_sensor uuid, interval_min double precision) RETURNS void
    LANGUAGE plpgsql AS $$
DECLARE
    sensor_filter text := '';
BEGIN
    IF target_sensor IS NOT NULL THEN
        sensor_filter := format('AND sensor_id = %L', target_sensor);
    END IF;

    EXECUTE format(
        'DELETE FROM %s
         WHERE created_at < NOW() - (%L || '' minutes'')::interval
         %s',
        tbl, interval_min, sensor_filter
        );
END;
$$;

------------------------------------------------------------------------------------------------------------------------
------------------------------------------ MIGRATE EXISTING STORAGE TRIGGERS -------------------------------------------
------------------------------------------------------------------------------------------------------------------------

-----
-- Replaces the old per-sensor ring buffer triggers (<tbl>_trigger -> check_data_storage_<tbl>()) of existing sensors
-- with the new generic storage mode trigger. At this point no sensor is grouped, so all use their own data table.
-----
DO $$
DECLARE
    v_sensor       record;
    v_tbl          text;
    v_storage_type text;
BEGIN
    FOR v_sensor IN SELECT id, storage_type FROM sensor LOOP
        v_tbl := senor_id_to_table_name(v_sensor.id);

        IF to_regclass(quote_ident(v_tbl)) IS NULL THEN
            CONTINUE;
        END IF;

        -- Remove old trigger + its sensor specific function --

        EXECUTE format('DROP TRIGGER IF EXISTS %I ON %I', v_tbl || '_trigger', v_tbl);
        EXECUTE format('DROP FUNCTION IF EXISTS %I()', 'check_data_storage_' || v_tbl);

        -- Register new generic trigger for sensors with an active ring buffer storage mode --

        v_storage_type := upper(trim(BOTH '"' FROM v_sensor.storage_type));

        IF v_storage_type IN ('RINGBUFFERCOUNT', 'RINGBUFFERINTERVAL') THEN
            PERFORM create_storage_mode_trigger(v_tbl, v_sensor.id);
        END IF;
    END LOOP;
END;
$$;
