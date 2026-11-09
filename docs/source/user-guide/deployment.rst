.. _deployment:

Production deployment
=====================

Some considerations for deployments.


Config values
-------------

To ease development we set `default_verified` to be `true` by default. 
This might not be desirable for production deployments so keep in mind to turn it off by setting it to `false`.


Generate JWT keypair
--------------------

The production compose file expects a key pair to be present in the configuration directory.

An example generation command using the `openssl` command:

.. code:: bash
    :caption: Bash

    openssl genpkey -algorithm RSA -out key.pem -pkeyopt rsa_keygen_bits:2048
    openssl rsa -pubout -in key.pem -out key.pub.pem

Now place the two `.pem` files into `config/jwt/`. During startup the log should indicate that custom keys are used.


Set URL in SBMI
---------------

In `services/sbmi/public/config.json` you must set `apiUrl` to the URL where the browser can reach sensbee.

Compose mounts this file into the container, so changes apply after a page reload without a rebuild.
Keep in mind that the access rights are the same as on the host.


Reverse proxy
-------------

Deployments should always combine the compose stack with a reverse proxy.
Exposing the stack as is not supported! 

The following ports should be forwareded by your reverse proxy:
SensBee HTTP
SBMI HTTP (and WebSocket upgrade)
Mosquitto TCP Ports

Consult the production compose file for more details.