.. _sbmi:

SensBee Management Interface
===================================

**SBMI** is a standalone web application providing a visual interface for sensor and user management functionalities. 

With a running :ref:`docker` it can be accessed via:

.. code-block::

   http://localhost:8082

Internally, the frontend communicates with the SensBee backend's REST API.

.. note::
   All credentials for SBMI are the same as for SensBee.


Sensor creation
---------------

Any user may create their own sensors.

Click on `Sensors` and then on the `+` sign. Now fill out the form to create a sensor.


Editing sensors and sensor groups
---------------------------------

Open the info of a sensor or sensor group and click on the edit (pencil) button. Besides name, description and the
other settings, the form allows to change the columns (see :ref:`ref-sensor-editing`):

- Existing columns can be renamed and get a new type, unit or ingest mode, they keep their stored data.
- `Add column` adds a new column, which is empty for the data that was already stored.
- The remove button next to a column removes it together with its stored data.

Changes that affect the stored data, i.e. removed columns and type changes that may change stored values (e.g. `FLOAT`
to `INT`), are listed in a confirmation dialog when saving. Confirming it applies them, e.g. values are rounded and
values that can't be converted become NULL.

The columns of a sensor in a group are only shown in its edit form, they can be changed in the edit form of the group
for all its sensors at once.


Sensor related resources
------------------------

A user can create other resources associated with sensors they can access.


Data transfomer 


Event handler


Other resources
---------------
User and roles may be created by users with the admin role. Consult :ref:`ref-roles` for an overview on how to assign roles to users.