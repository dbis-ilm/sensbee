<a id="ref-sensor-groups"></a>

# Sensor Groups

Sensor groups offer a logical and physical bundling of various different sensors with the same data schema.
This allows to manage a shared group schema and add arbitrary sensor entries with low effort, without replication of the schema.

Internally, sensors of the same group store their data in a shared database group table. Consequently, column types, names,
and ingestion modes are identical for all sensors. Grouped sensor no longer posses an own entry in the sensor schema table.
Instead, they retrieve their column layout from the central schema entry in the sensor group schema table. The physical
group layer is abstracted from the user by the API and does not has any impact on ingesting or retrieving data,
which follows the same workflow and API endpoints as for regular sensors.

However, apart from the physical data storage, each grouped sensor remains its own entity with all functionality of regular
non-grouped sensors. This includes permission handling, API keys, storage modes, and much more.

In general, groups itself are standalone entities. This means, that groups can exist without sensor added to them.
Consequently, groups that are no longer needed must be deleted manually. Please note that groups can only be removed
if they have no more sensors attached to them!

**Permissions**

In contrast to sensors, groups do not offer a specific permission handling. Any user can create a new sensor group.
However, groups can only be viewed and edited by the group owner or an admin. This also includes adding already existing or newly
created sensors to a group. If an existing sensor should be added to a group, the user needs EDIT permissions for the sensor.

**Sensor To Group Migration**

When adding an existing sensor (with existing data) to a group, the API allows to specify how the existing sensor data
should be handled:

- PURGE removes all previous sensor data
- MIGRATE copies the existing sensor data from the previous sensor table to the new group table. This however only works
  if the column schema of the sensor matches the group schema!

**Column Changes**

The columns of a group can be changed by the group owner or an admin, following the same rules as for regular sensors
(see [Sensor Editing](sensor.md#ref-sensor-editing)): renaming, changing data types, units and ingestion types, as well as adding and removing
columns. The changes apply to all sensors of the group and their stored data at once. Incremental columns keep
incrementing the values of each sensor separately.

Grouped sensors can’t change their columns themselves. After a column change, sensors added to the group via MIGRATE
must match the changed group schema.

**Data Retrieval / Ingestion**

Internally, the group data table feature a new column “sensor_id” to identify data tuples belonging to the individual group members.
This mechanism is completely handled internally and hidden from the user and the API endpoints. Consequently, data ingestion
and data retrievals can use the same workflow and endpoints for both regular sensors and grouped sensors. This also includes
the data transformation logic!
