-----
-- Grouped sensor data lives in shared group tables and can't be restored into per-sensor tables automatically.
-- Abort the down migration if any group still exists, groups must be dissolved/deleted beforehand.
-----
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM sensor_group) THEN
        RAISE EXCEPTION 'Cannot revert sensor groups migration: sensor groups still exist. Delete all groups first.';
    END IF;
END;
$$;

-----
-- Restore previous per-sensor ring buffer trigger generators (required by the trigger migration below)
-----
CREATE OR REPLACE FUNCTION create_ring_buffer_count(tbl character varying, num bigint) RETURNS void
    LANGUAGE plpgsql
    AS $_$
BEGIN
    EXECUTE format('create or replace function %I()
    returns trigger language plpgsql as
    $$
    begin
        delete from %I
        where ctid IN (
            select ctid
            from (
                select ctid,
                       row_number() over (order by created_at desc) as rn
                from %I) sub
            where rn > %s
        );
        return null;
    end;
    $$;',
    'check_data_storage_' || tbl, tbl, tbl, num);

    EXECUTE format('create or replace trigger %I after insert on %I
                for each statement
                execute function %I()',
    tbl || '_trigger', tbl, 'check_data_storage_' || tbl);
END;
$_$;

CREATE OR REPLACE FUNCTION create_ring_buffer_interval(tbl character varying, interval_min double precision) RETURNS void
    LANGUAGE plpgsql
    AS $_$
BEGIN
    EXECUTE format('create or replace function %I()
    returns trigger language plpgsql as
    $$
    begin
        delete from %I
        where created_at < NOW() - (''%s minutes'')::interval;
        return null;
    end;
    $$;',
    'check_data_storage_' || tbl, tbl, interval_min);

    EXECUTE format('create or replace trigger %I after insert on %I
                for each statement
                execute function %I()',
    tbl || '_trigger', tbl, 'check_data_storage_' || tbl);
END;
$_$;

-----
-- Replace the generic storage mode triggers with the previous per-sensor ring buffer triggers
-- (<tbl>_trigger -> check_data_storage_<tbl>()) created by create_ring_buffer_count/interval of the init migration.
-----
DO $$
DECLARE
    v_sensor       record;
    v_tbl          text;
    v_storage_type text;
    v_params       jsonb;
BEGIN
    FOR v_sensor IN SELECT id, storage_type, storage_params FROM sensor LOOP
        v_tbl := senor_id_to_table_name(v_sensor.id);

        IF to_regclass(quote_ident(v_tbl)) IS NULL THEN
            CONTINUE;
        END IF;

        EXECUTE format('DROP TRIGGER IF EXISTS %I ON %I', v_tbl || '_storage_mode_trigger', v_tbl);

        v_storage_type := upper(trim(BOTH '"' FROM v_sensor.storage_type));
        v_params := v_sensor.storage_params::jsonb;

        IF v_storage_type = 'RINGBUFFERCOUNT' THEN
            PERFORM create_ring_buffer_count(v_tbl, (v_params->>'count')::bigint);
        ELSIF v_storage_type = 'RINGBUFFERINTERVAL' THEN
            PERFORM create_ring_buffer_interval(v_tbl, (v_params->>'interval')::double precision);
        END IF;
    END LOOP;
END;
$$;

ALTER TABLE sensor DROP COLUMN IF EXISTS group_id;

DROP TABLE IF EXISTS sensor_group_schema;
DROP TABLE IF EXISTS sensor_group;

DROP FUNCTION IF EXISTS create_sensor_column_ingest_incremental(character varying, character varying, boolean);

DROP FUNCTION IF EXISTS trigger_enforce_storage_mode_for();
DROP FUNCTION IF EXISTS enforce_group_storage_mode();
DROP FUNCTION IF EXISTS enforce_storage_mode_for(regclass, uuid);
DROP FUNCTION IF EXISTS ensure_ring_buffer_count_storage(regclass, uuid, bigint);
DROP FUNCTION IF EXISTS ensure_ring_buffer_interval_storage(regclass, uuid, double precision);
DROP FUNCTION IF EXISTS create_storage_mode_trigger(character varying, uuid);
DROP FUNCTION IF EXISTS create_group_storage_mode_trigger(character varying);
DROP FUNCTION IF EXISTS drop_storage_mode_trigger(character varying);

-----
-- Restore tbl_name column and its values
-----
ALTER TABLE sensor ADD COLUMN IF NOT EXISTS tbl_name varchar(50);
UPDATE sensor SET tbl_name = senor_id_to_table_name(id);
ALTER TABLE sensor ALTER COLUMN tbl_name SET NOT NULL;

-----
-- -- Restore previous incremental sensor data ingest trigger
-----
CREATE OR REPLACE FUNCTION create_sensor_column_ingest_incremental(tbl character varying, col character varying) RETURNS void
    LANGUAGE plpgsql
    AS $_$
DECLARE
hash_val text := hashed_col_name(tbl, col, 8);
BEGIN
EXECUTE format('create or replace function %I()
    returns trigger language plpgsql as
    $$
    begin
        new.%I := add_values((select %I from %I order by created_at desc limit 1), new.%I);
        return new;
    end;
    $$;',
               'incr_sdata_ingest_' || hash_val, col, col, tbl, col);

EXECUTE format('create or replace trigger %I before insert on %I
                for each row
                execute function %I()',
               '_' || hash_val || '_ingest', tbl, 'incr_sdata_ingest_' || hash_val);
END;
$_$;
